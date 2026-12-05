<script lang="ts">
	import { getContext, onDestroy, tick, untrack } from 'svelte';
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import LinkAuditPanel from '#lib/components/LinkAuditPanel.svelte';
	import PreviewPaginationBar from '#lib/components/PreviewPaginationBar.svelte';
	import PreviewProgressBar from '#lib/components/PreviewProgressBar.svelte';
	import type { ToastLevel } from '#lib/components/CyberToastStack.svelte';
	import {
		auditDatasetLinks,
		fetchMediaFilePreviewWithProgress,
		findCanonicalClaimInDataset,
		formatBytes,
		getMediaDownloadUrl,
		parsePreviewDataset,
		renderParsedPreviewSrcDoc,
		type DatasetLinkAudit,
		type MergeLinkAudit,
		type PreviewLoadProgress
	} from '#lib/utils/attackHelpers.ts';

	export interface MediaPreviewItem {
		relativePath: string;
		filename: string;
		fileType: 'csv' | 'json';
		size: number;
		content: string;
		truncated: boolean;
		recordCount?: number;
		fieldCount?: number;
		mergedFileCount?: number;
		skippedCount?: number;
		skippedFiles?: string[];
		durationMs?: number;
		isMergedOutput: boolean;
		linkAudit?: MergeLinkAudit;
	}

	type PreviewTab = 'render' | 'raw';

	interface Props {
		item: MediaPreviewItem;
		theme?: 'dark' | 'light';
		expanded?: boolean;
		collapsible?: boolean;
		showOpenStudio?: boolean;
		onRename?: (relativePath: string, newName: string) => Promise<unknown>;
		onOpenInEditor?: (filename: string, content: string, fileType: 'csv' | 'json') => void;
		onOpenStudio?: () => void;
		onLog?: (level: string, msg: string) => void;
	}

	let {
		item,
		theme = 'dark',
		expanded = $bindable(true),
		collapsible = false,
		showOpenStudio = false,
		onRename,
		onOpenInEditor,
		onOpenStudio,
		onLog
	}: Props = $props();

	const toastCtx = getContext<{
		push: (input: { level?: ToastLevel; title: string; message: string; durationMs?: number }) => void;
	} | undefined>('jutak-toast');

	function notify(level: ToastLevel, title: string, message: string, durationMs = 4000) {
		toastCtx?.push({ level, title, message, durationMs });
	}

	const INITIAL_SLICE_MAX_BYTES = 1024 * 1024;
	const FULL_PREVIEW_MAX_BYTES = 64 * 1024 * 1024;
	const RAW_DOM_SLICE_CHARS = 512 * 1024;

	let previewTab: PreviewTab = $state('render');
	let canvasOverride: boolean | null = $state(null);
	let lastThemeProp: 'dark' | 'light' = untrack(() => theme);
	let previewDark = $derived(canvasOverride ?? theme === 'dark');
	let copiedPreview = $state(false);

	let fullPreviewOverride = $state<{
		relativePath: string;
		content: string;
		truncated: boolean;
		loadedBytes: number;
		totalSize: number;
	} | null>(null);
	let loadingFullPreview = $state(false);
	let loadProgress = $state<PreviewLoadProgress | null>(null);
	let loadError = $state<string | null>(null);
	let userCancelledLoad = $state(false);
	let activeAbortController: AbortController | null = null;
	let loadToken = 0;

	let pageSize = $state(250);
	let currentPage = $state(0);
	let rawVisibleChars = $state(RAW_DOM_SLICE_CHARS);
	let linkAuditExpanded = $state(false);
	let linkAuditColumn = $state('auto');
	let linkRespectRejected = $state(false);

	let hasFullOverride = $derived(fullPreviewOverride?.relativePath === item.relativePath);
	let activeContent = $derived(hasFullOverride ? fullPreviewOverride!.content : item.content);
	let activeTruncated = $derived(hasFullOverride ? fullPreviewOverride!.truncated : item.truncated);
	let activeLoadedBytes = $derived(
		hasFullOverride
			? fullPreviewOverride!.loadedBytes
			: activeTruncated
				? Math.min(item.size, item.content.length)
				: item.size || item.content.length
	);
	let parsedDataset = $derived(parsePreviewDataset(activeContent, item.fileType, activeTruncated));
	let totalLoadedRows = $derived(parsedDataset.loadedRows);
	let displayRecordCount = $derived(
		item.recordCount ?? (!activeTruncated && totalLoadedRows > 0 ? totalLoadedRows : undefined)
	);
	let displayFieldCount = $derived(
		item.fieldCount ?? (parsedDataset.loadedCols > 0 ? parsedDataset.loadedCols : undefined)
	);
	let totalPages = $derived(Math.max(1, Math.ceil(totalLoadedRows / pageSize)));
	let safePage = $derived(Math.min(currentPage, totalPages - 1));
	let rowOffset = $derived(safePage * pageSize);
	let isRawClipped = $derived(activeContent.length > rawVisibleChars);
	let visibleRawContent = $derived(
		isRawClipped ? activeContent.slice(0, rawVisibleChars) : activeContent
	);
	let datasetLinkAudit = $derived.by((): DatasetLinkAudit | null => {
		const shouldCompute = linkAuditExpanded || activeContent.length <= 2 * 1024 * 1024;
		if (shouldCompute && !parsedDataset.empty && !parsedDataset.parseError) {
			return auditDatasetLinks(parsedDataset, {
				column: linkAuditColumn,
				respectRejectedStatus: linkRespectRejected
			});
		}
		if (item.linkAudit) {
			return {
				detectedLinkColumns: ['link'],
				selectedColumn: 'auto',
				totalRows: item.recordCount ?? item.linkAudit.checked_records,
				checkedRows: item.linkAudit.checked_records,
				emptyRows: 0,
				uniqueCanonicalCount: item.linkAudit.unique_links,
				duplicateRowCount: item.linkAudit.duplicate_rows_found,
				duplicateGroupCount: item.linkAudit.sample_duplicates.length,
				invalidRuleCount: item.linkAudit.invalid_rule_rows,
				missingSchemeCount: item.linkAudit.missing_scheme_rows,
				mismatchBentukCatatCount: 0,
				rejectedStatusSkippedCount: 0,
				respectRejectedStatus: false,
				duplicateGroups: item.linkAudit.sample_duplicates.map((s) => ({
					canonical: s.canonical,
					totalCount: s.total_occurrences,
					firstRow: s.first_row,
					firstLine: s.first_row + 1,
					firstRaw: s.raw_examples[0] ?? s.canonical,
					duplicateRows: s.duplicate_rows.map((r) => ({
						row: r,
						line: r + 1,
						raw: s.raw_examples[1] ?? s.raw_examples[0] ?? s.canonical,
						sourceField: 'link'
					})),
					truncatedDuplicatesCount: Math.max(0, s.total_occurrences - 1 - s.duplicate_rows.length)
				})),
				invalidSamples: [],
				mismatchSamples: []
			};
		}
		return null;
	});
	let downloadUrl = $derived(getMediaDownloadUrl(item.relativePath, item.filename));

	let isRenaming = $state(false);
	let renameDraft = $state('');
	let renameBusy = $state(false);
	let renameError = $state<string | null>(null);
	let renameInputEl: HTMLInputElement | null = $state(null);
	let lastPathSeen: string | null = null;
	let lastContentSignature: string | null = null;

	onDestroy(() => {
		activeAbortController?.abort();
	});

	function cancelActiveFetch() {
		loadToken += 1;
		activeAbortController?.abort();
		activeAbortController = null;
	}

	function computeContentSignature(target: MediaPreviewItem): string {
		const slashIdx = target.relativePath.lastIndexOf('/');
		const folder = slashIdx >= 0 ? target.relativePath.slice(0, slashIdx) : '';
		const head = target.content.slice(0, 64);
		const tail = target.content.slice(-64);
		return `${folder}|${target.fileType}|${target.size}|${target.isMergedOutput}|${target.content.length}|${head}|${tail}`;
	}

	$effect(() => {
		if (theme !== lastThemeProp) {
			lastThemeProp = theme;
			canvasOverride = null;
		}
	});

	function resetAndMaybeAutoLoad(sig: string) {
		lastContentSignature = sig;
		cancelActiveFetch();
		expanded = true;
		previewTab = 'render';
		currentPage = 0;
		rawVisibleChars = RAW_DOM_SLICE_CHARS;
		fullPreviewOverride = null;
		loadProgress = null;
		loadError = null;
		userCancelledLoad = false;
		loadingFullPreview = false;

		if (!item.truncated || item.size <= 0) return;
		const autoMaxBytes =
			item.size <= FULL_PREVIEW_MAX_BYTES
				? FULL_PREVIEW_MAX_BYTES
				: !item.content
					? INITIAL_SLICE_MAX_BYTES
					: 0;
		if (autoMaxBytes <= 0) return;

		const targetPath = item.relativePath;
		const targetSize = item.size;
		const targetName = item.filename;
		queueMicrotask(() => {
			void runPreviewFetch(targetPath, targetName, targetSize, autoMaxBytes, true);
		});
	}

	$effect(() => {
		const sig = computeContentSignature(item);
		if (item.relativePath !== lastPathSeen) {
			const prevPath = lastPathSeen;
			lastPathSeen = item.relativePath;
			isRenaming = false;
			renameError = null;
			// Preserve active Raw/Render tab, pagination, and loaded full content when only renamed in-place
			if (sig !== lastContentSignature) {
				resetAndMaybeAutoLoad(sig);
			} else {
				const loaded = untrack(() => fullPreviewOverride);
				if (loaded && loaded.relativePath === prevPath) {
					fullPreviewOverride = { ...loaded, relativePath: item.relativePath };
				} else if (!loaded && untrack(() => loadingFullPreview)) {
					resetAndMaybeAutoLoad(sig);
				}
			}
		} else if (sig !== lastContentSignature) {
			resetAndMaybeAutoLoad(sig);
		}
	});

	function stripKnownExt(name: string): string {
		const lower = name.toLowerCase();
		if (lower.endsWith('.csv')) return name.slice(0, -4);
		if (lower.endsWith('.json')) return name.slice(0, -5);
		return name;
	}

	async function startRename() {
		renameDraft = stripKnownExt(item.filename);
		renameError = null;
		isRenaming = true;
		await tick();
		renameInputEl?.focus();
		renameInputEl?.select();
	}

	function cancelRename() {
		isRenaming = false;
		renameError = null;
	}

	async function submitRename() {
		if (!onRename || renameBusy) return;
		const trimmed = renameDraft.trim();
		if (!trimmed) {
			renameError = 'Filename cannot be empty.';
			return;
		}
		renameBusy = true;
		renameError = null;
		try {
			await onRename(item.relativePath, trimmed);
			isRenaming = false;
		} catch (err) {
			renameError = err instanceof Error ? err.message : 'Unable to rename file';
		} finally {
			renameBusy = false;
		}
	}

	function handleRenameKeydown(event: KeyboardEvent) {
		if (event.key === 'Enter') {
			event.preventDefault();
			void submitRename();
		} else if (event.key === 'Escape') {
			event.preventDefault();
			cancelRename();
		}
	}

	async function handleCopyPreview() {
		if (!activeContent) return;
		try {
			await navigator.clipboard.writeText(activeContent);
			copiedPreview = true;
			onLog?.('FILE', `Copied preview of ${item.filename}`);
			notify('success', 'COPIED TO CLIPBOARD', `Copied ${item.filename} preview.`);
			setTimeout(() => {
				copiedPreview = false;
			}, 1800);
		} catch {
			notify('error', 'CLIPBOARD BLOCKED', 'Clipboard permission denied.');
		}
	}

	async function runPreviewFetch(
		targetPath: string,
		targetName: string,
		expectedSize: number,
		maxBytes = FULL_PREVIEW_MAX_BYTES,
		silent = false
	) {
		cancelActiveFetch();
		const myToken = loadToken;
		const controller = new AbortController();
		activeAbortController = controller;
		loadingFullPreview = true;
		loadError = null;
		userCancelledLoad = false;
		loadProgress = {
			loadedBytes: 0,
			totalBytes: Math.min(expectedSize || maxBytes, maxBytes),
			percent: 2,
			phase: 'downloading'
		};

		try {
			const res = await fetchMediaFilePreviewWithProgress(targetPath, maxBytes, {
				expectedBytes: expectedSize,
				signal: controller.signal,
				onProgress: (prog) => {
					if (myToken === loadToken) {
						loadProgress = prog;
					}
				}
			});
			if (myToken !== loadToken || item.relativePath !== targetPath) return;

			const loadedByteEst = res.truncated ? Math.min(res.size, maxBytes) : res.size;
			fullPreviewOverride = {
				relativePath: res.relative_path,
				content: res.content,
				truncated: res.truncated,
				loadedBytes: loadedByteEst,
				totalSize: res.size
			};
			onLog?.(
				'FILE',
				`Loaded ${res.truncated ? 'partial' : 'complete'} preview (${formatBytes(loadedByteEst)} / ${formatBytes(res.size)}) for ${targetName}`
			);
			if (!silent) {
				notify(
					res.truncated ? 'warning' : 'success',
					res.truncated ? 'LOADED FIRST 64 MB' : 'FULL PREVIEW LOADED',
					res.truncated
						? `${targetName} exceeds 64 MB; showing first 64 MB (${formatBytes(res.size)} total).`
						: `Loaded all records of ${targetName} (${formatBytes(res.size)}).`
				);
			}
		} catch (err) {
			if (myToken !== loadToken || item.relativePath !== targetPath) return;
			if (err instanceof DOMException && err.name === 'AbortError') {
				userCancelledLoad = true;
				loadError = null;
				return;
			}
			const msg = err instanceof Error ? err.message : 'Unable to load full preview';
			loadError = msg;
			if (!silent) {
				notify('error', 'LOAD FULL FAILED', msg);
			}
		} finally {
			if (myToken === loadToken) {
				loadingFullPreview = false;
				activeAbortController = null;
			}
		}
	}

	async function handleLoadFullPreview() {
		if (loadingFullPreview) return;
		await runPreviewFetch(
			item.relativePath,
			item.filename,
			item.size,
			FULL_PREVIEW_MAX_BYTES,
			false
		);
	}

	function handleCancelLoadPreview() {
		if (!loadingFullPreview) return;
		userCancelledLoad = true;
		cancelActiveFetch();
		loadingFullPreview = false;
	}

	function setPageSize(nextSize: number) {
		pageSize = nextSize;
		currentPage = 0;
	}
</script>

<section class="cyber-panel" aria-labelledby="merged-preview-heading">
	<header class="cyber-panel-header">
		<div class="header-left">
			<div class="terminal-label" id="merged-preview-heading">
				<CyberIcon name={item.isMergedOutput ? 'layers' : 'eye'} size={16} />
				<span>{item.isMergedOutput ? 'Merged Output Preview' : 'Uploaded File Preview'}</span>
			</div>
			<span
				class="cyber-badge"
				class:cyber-badge-csv={item.fileType === 'csv'}
				class:cyber-badge-json={item.fileType === 'json'}
			>
				{item.fileType.toUpperCase()} · {formatBytes(item.size)}
			</span>
			{#if displayRecordCount !== undefined}
				<span class="cyber-badge cyber-badge-cyan">
					{displayRecordCount} rec · {displayFieldCount ?? 0} cols
				</span>
			{/if}
		</div>

		<div class="header-actions">
			{#if expanded}
				<div class="subtab-group" role="group" aria-label="Output view mode">
					<button
						type="button"
						class="subtab"
						class:active={previewTab === 'render'}
						onclick={() => (previewTab = 'render')}
					>
						{item.fileType === 'csv' ? 'Table' : 'Structured'}
					</button>
					<button
						type="button"
						class="subtab"
						class:active={previewTab === 'raw'}
						onclick={() => (previewTab = 'raw')}
					>
						Raw
					</button>
				</div>

				<button
					type="button"
					class="cyber-btn cyber-btn-ghost btn-compact"
					onclick={() => (canvasOverride = !previewDark)}
				>
					{previewDark ? 'Dark Canvas' : 'Light Canvas'}
				</button>
			{/if}

			{#if showOpenStudio && onOpenStudio}
				<button type="button" class="cyber-btn btn-compact" onclick={onOpenStudio}>
					<CyberIcon name="database" size={13} />
					<span>Merge Studio</span>
				</button>
			{/if}

			{#if collapsible}
				<button
					type="button"
					class="cyber-btn cyber-btn-ghost btn-compact"
					onclick={() => (expanded = !expanded)}
				>
					{expanded ? 'Collapse' : 'Show Preview'}
				</button>
			{/if}
		</div>
	</header>

	<div class="preview-meta-bar">
		<div class="preview-identity">
			<div class="preview-filename-row">
				{#if isRenaming}
					<div class="rename-inline-form">
						<input
							bind:this={renameInputEl}
							type="text"
							class="cyber-input rename-input mono"
							bind:value={renameDraft}
							onkeydown={handleRenameKeydown}
							placeholder="custom-merged-name"
							aria-label="New merged output filename"
							disabled={renameBusy}
						/>
						<span class="ext-suffix mono">.{item.fileType}</span>
						<button
							type="button"
							class="cyber-btn cyber-btn-primary btn-compact"
							disabled={renameBusy}
							onclick={submitRename}
						>
							<CyberIcon name="check" size={13} />
							<span>{renameBusy ? 'Saving...' : 'Save'}</span>
						</button>
						<button
							type="button"
							class="cyber-btn cyber-btn-ghost btn-compact"
							disabled={renameBusy}
							onclick={cancelRename}
						>
							<CyberIcon name="x" size={13} />
							<span>Cancel</span>
						</button>
					</div>
				{:else}
					<span class="active-filename mono" title={item.relativePath}>{item.filename}</span>
					{#if onRename}
						<button
							type="button"
							class="cyber-btn cyber-btn-ghost btn-compact"
							onclick={startRename}
							title="Rename output file on server disk"
						>
							<CyberIcon name="edit" size={13} />
							<span>Rename</span>
						</button>
					{/if}
				{/if}
			</div>

			{#if renameError}
				<div class="rename-error mono" role="alert">{renameError}</div>
			{/if}

			<div class="preview-path mono" title={item.relativePath}>
				<span>media/{item.relativePath}</span>
				{#if item.mergedFileCount !== undefined}
					<span class="meta-sep">·</span>
					<span>Merged {item.mergedFileCount} source file(s) in {item.durationMs ?? 0}ms</span>
				{/if}
			</div>
		</div>

		<div class="preview-btn-group">
			<a
				href={getMediaDownloadUrl(item.relativePath, item.filename)}
				download={item.filename}
				class="cyber-btn cyber-btn-primary btn-compact"
			>
				<CyberIcon name="download" size={13} />
				<span>Download .{item.fileType.toUpperCase()}</span>
			</a>
			<button type="button" class="cyber-btn btn-compact" onclick={handleCopyPreview}>
				<CyberIcon name={copiedPreview ? 'check' : 'copy'} size={13} />
				<span>{copiedPreview ? 'Copied' : 'Copy'}</span>
			</button>
			{#if onOpenInEditor}
				<button
					type="button"
					class="cyber-btn btn-compact"
					onclick={() => onOpenInEditor(item.filename, activeContent, item.fileType)}
				>
					<CyberIcon name="file-code" size={13} />
					<span>Open in Editor</span>
				</button>
			{/if}
			<a
				href={`/playbook?media=${encodeURIComponent(item.relativePath)}`}
				class="cyber-btn btn-compact"
				title="Ekstrak link & domain unik non-duplikat ke Playbook Hackathon 303"
			>
				<CyberIcon name="shield" size={13} />
				<span>Playbook 303 -&gt;</span>
			</a>
		</div>
	</div>

	{#if item.skippedCount && item.skippedCount > 0}
		<div class="warn-banner mono">
			<CyberIcon name="alert" size={14} />
			<span>
				Skipped {item.skippedCount} invalid file(s): {item.skippedFiles?.slice(0, 3).join(' | ')}
			</span>
		</div>
	{/if}

	{#if loadingFullPreview && loadProgress}
		<PreviewProgressBar
			mode="loading"
			percent={loadProgress.percent}
			title={loadProgress.phase === 'parsing'
				? `Parsing & indexing ${item.filename}...`
				: `Loading complete dataset (${item.filename})...`}
			detail={item.recordCount
				? `Streaming all ${item.recordCount} merged records for full inspection`
				: 'Streaming full file into preview stage'}
			loadedBytes={loadProgress.loadedBytes}
			totalBytes={loadProgress.totalBytes}
			loadedRecords={totalLoadedRows > 0 ? totalLoadedRows : undefined}
			totalRecords={item.recordCount}
			cancelActionLabel="Cancel"
			onCancelAction={handleCancelLoadPreview}
			downloadHref={downloadUrl}
			downloadFilename={item.filename}
		/>
	{:else if loadError}
		<PreviewProgressBar
			mode="error"
			percent={item.size > 0 ? Math.round((activeLoadedBytes / item.size) * 100) : 0}
			title={`Cannot load complete preview: ${loadError}`}
			detail={totalLoadedRows > 0
				? `Showing ${totalLoadedRows} partial record(s) — retry or download complete file.`
				: 'Preview unavailable in browser — retry or download complete file.'}
			loadedBytes={activeLoadedBytes}
			totalBytes={item.size}
			loadedRecords={totalLoadedRows}
			totalRecords={item.recordCount}
			primaryActionLabel="Retry Load All"
			onPrimaryAction={handleLoadFullPreview}
			downloadHref={downloadUrl}
			downloadFilename={item.filename}
		/>
	{:else if parsedDataset.parseError}
		<PreviewProgressBar
			mode={activeTruncated ? 'partial' : 'error'}
			percent={item.size > 0 ? Math.round((activeLoadedBytes / item.size) * 100) : 0}
			title={activeTruncated
				? `File slice cannot be parsed completely (${formatBytes(item.size)} total)`
				: `Preview parse failed: ${parsedDataset.parseError}`}
			detail={parsedDataset.parseError}
			loadedBytes={activeLoadedBytes}
			totalBytes={item.size}
			loadedRecords={totalLoadedRows}
			totalRecords={item.recordCount}
			primaryActionLabel={activeTruncated ? `Load up to 64 MB` : 'Retry'}
			onPrimaryAction={handleLoadFullPreview}
			downloadHref={downloadUrl}
			downloadFilename={item.filename}
		/>
	{:else if activeTruncated}
		{@const pctLoaded = item.size > 0 ? Math.round((activeLoadedBytes / item.size) * 100) : 0}
		{@const exceedsCap = item.size > FULL_PREVIEW_MAX_BYTES}
		<PreviewProgressBar
			mode="partial"
			percent={pctLoaded}
			title={userCancelledLoad
				? `Full preview loading paused at ${pctLoaded}%`
				: exceedsCap
					? `Exceeds 64 MB browser preview limit (${formatBytes(item.size)})`
					: `Showing partial preview slice (${totalLoadedRows} records)`}
			detail={exceedsCap
				? activeLoadedBytes >= FULL_PREVIEW_MAX_BYTES
					? `Loaded maximum 64 MB slice in browser — use Download Complete for all ${item.recordCount ?? 'remaining'} records.`
					: `Loaded initial slice — load up to 64 MB or Download Complete for the full file.`
				: `Click Load All Records to display every record in this file.`}
			loadedBytes={activeLoadedBytes}
			totalBytes={item.size}
			loadedRecords={totalLoadedRows}
			totalRecords={item.recordCount}
			primaryActionLabel={exceedsCap && activeLoadedBytes >= FULL_PREVIEW_MAX_BYTES
				? undefined
				: exceedsCap
					? 'Load First 64 MB'
					: 'Load All Records'}
			onPrimaryAction={handleLoadFullPreview}
			downloadHref={downloadUrl}
			downloadFilename={item.filename}
		/>
	{/if}

	{#if expanded && previewTab === 'render'}
		<PreviewPaginationBar
			{totalLoadedRows}
			totalFileRecords={item.recordCount}
			{pageSize}
			{currentPage}
			onChangePageSize={setPageSize}
			onChangePage={(p) => (currentPage = p)}
		/>
	{/if}

	{#if expanded}
		<div class="merged-stage">
			{#if previewTab === 'raw'}
				{#if isRawClipped}
					<div class="raw-slice-bar mono">
						<span>
							Showing first {formatBytes(rawVisibleChars)} of {formatBytes(activeContent.length)} in Raw view
						</span>
						<div class="raw-slice-actions">
							<button
								type="button"
								class="cyber-btn btn-compact"
								onclick={() => (rawVisibleChars += RAW_DOM_SLICE_CHARS)}
							>
								Show +{formatBytes(RAW_DOM_SLICE_CHARS)}
							</button>
							{#if activeContent.length <= 4 * 1024 * 1024}
								<button
									type="button"
									class="cyber-btn cyber-btn-ghost btn-compact"
									onclick={() => (rawVisibleChars = activeContent.length)}
								>
									Show All Raw
								</button>
							{/if}
						</div>
					</div>
				{/if}
				<pre class="code-dump mono">{visibleRawContent || (loadingFullPreview ? '// Loading file content...' : '// Empty file')}</pre>
			{:else if loadingFullPreview && !activeContent}
				<div class="loading-stage-placeholder mono">
					&gt;_ Streaming {item.filename} ({formatBytes(item.size)})...
				</div>
			{:else if loadError && !activeContent}
				<div class="loading-stage-placeholder mono">
					&gt;_ Preview could not be loaded ({loadError}). Click Retry Load All or Download Complete above.
				</div>
			{:else}
				<iframe
					title={`Merged preview for ${item.relativePath}`}
					class="merged-iframe"
					sandbox=""
					srcdoc={renderParsedPreviewSrcDoc(parsedDataset, previewDark, {
						rowOffset,
						maxRows: pageSize,
						maxTreeItems: pageSize
					})}
				></iframe>
			{/if}
		</div>

		{#if !parsedDataset.empty && !parsedDataset.parseError && (datasetLinkAudit || activeContent.length > 0)}
			<div class="preview-link-audit-wrap">
				<LinkAuditPanel
					audit={datasetLinkAudit}
					isBusy={loadingFullPreview}
					bind:expanded={linkAuditExpanded}
					bind:selectedColumn={linkAuditColumn}
					bind:respectRejectedStatus={linkRespectRejected}
					onCheckCandidate={(candidate, col, rej) =>
						findCanonicalClaimInDataset(parsedDataset, candidate, {
							column: col,
							respectRejectedStatus: rej
						})}
				/>
			</div>
		{/if}
	{/if}
</section>

<style>
	.header-left,
	.header-actions {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.48rem;
	}

	.btn-compact {
		padding: 0.34rem 0.62rem;
		font-size: 0.72rem;
	}

	.preview-meta-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.65rem;
		padding: 0.65rem 0.95rem;
		background: var(--bg-subheader);
		border-bottom: 1px solid var(--border-subtle);
	}

	.preview-identity {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
		min-width: 0;
		flex: 1 1 280px;
	}

	.preview-filename-row {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.45rem;
	}

	.active-filename {
		font-size: 0.82rem;
		font-weight: 700;
		color: var(--text-heading);
		word-break: break-all;
	}

	.rename-inline-form {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.35rem;
	}

	.rename-input {
		width: min(260px, 55vw);
		padding: 0.28rem 0.55rem;
		font-size: 0.76rem;
	}

	.ext-suffix {
		font-size: 0.74rem;
		font-weight: 700;
		color: var(--cyber-cyan);
	}

	.rename-error {
		font-size: 0.71rem;
		color: var(--status-danger);
	}

	.preview-path {
		font-size: 0.7rem;
		color: var(--text-secondary);
		word-break: break-all;
	}

	.meta-sep {
		margin: 0 0.3rem;
		color: var(--text-muted);
	}

	.preview-btn-group {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.subtab-group {
		display: inline-flex;
		padding: 2px;
		border-radius: 6px;
		border: 1px solid var(--border-dim);
		background: var(--bg-input);
		gap: 2px;
	}

	.subtab {
		padding: 0.24rem 0.58rem;
		border-radius: 4px;
		border: none;
		background: transparent;
		color: var(--text-secondary);
		font-family: var(--font-sans);
		font-size: 0.71rem;
		font-weight: 600;
		cursor: pointer;
	}

	.subtab.active {
		background: linear-gradient(135deg, #0284c7, #2563eb);
		color: #ffffff;
	}

	.warn-banner {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.5rem 0.95rem;
		background: var(--notice-bg);
		border-bottom: 1px solid var(--notice-border);
		color: var(--notice-text);
		font-size: 0.72rem;
	}

	.raw-slice-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.45rem;
		padding: 0.45rem 0.95rem;
		background: var(--bg-subpanel);
		border-bottom: 1px solid var(--border-subtle);
		font-size: 0.7rem;
		color: var(--text-secondary);
	}

	.raw-slice-actions {
		display: flex;
		align-items: center;
		gap: 0.35rem;
	}

	.loading-stage-placeholder {
		padding: 1.5rem 1rem;
		font-size: 0.78rem;
		color: var(--text-muted);
	}

	.preview-link-audit-wrap {
		padding: 0.7rem 0.95rem 0.95rem;
		border-top: 1px solid var(--border-subtle);
		background: var(--bg-panel);
	}

	.merged-stage {
		background: var(--bg-input);
		border-bottom-left-radius: var(--radius-lg);
		border-bottom-right-radius: var(--radius-lg);
		overflow: hidden;
	}

	.merged-iframe {
		display: block;
		width: 100%;
		height: 450px;
		border: none;
		background: var(--bg-input);
	}

	.code-dump {
		margin: 0;
		padding: 0.9rem 1rem;
		max-height: 450px;
		overflow: auto;
		font-size: 0.75rem;
		line-height: 1.55;
		color: var(--text-primary);
		white-space: pre;
	}
</style>
