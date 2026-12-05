<script lang="ts">
	import { getContext, tick, untrack } from 'svelte';
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import type { ToastLevel } from '#lib/components/CyberToastStack.svelte';
	import {
		buildPreviewSrcDoc,
		countLoadedPreviewRecords,
		fetchMediaFilePreview,
		formatBytes,
		getMediaDownloadUrl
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

	const FULL_PREVIEW_MAX_BYTES = 16 * 1024 * 1024;

	let previewTab: PreviewTab = $state('render');
	let canvasOverride: boolean | null = $state(null);
	let lastThemeProp: 'dark' | 'light' = untrack(() => theme);
	let previewDark = $derived(canvasOverride ?? theme === 'dark');
	let copiedPreview = $state(false);

	let fullPreviewOverride = $state<{
		relativePath: string;
		content: string;
		truncated: boolean;
	} | null>(null);
	let loadingFullPreview = $state(false);
	let pageSize = $state(250);
	let currentPage = $state(0);

	let hasFullOverride = $derived(fullPreviewOverride?.relativePath === item.relativePath);
	let activeContent = $derived(hasFullOverride ? fullPreviewOverride!.content : item.content);
	let activeTruncated = $derived(hasFullOverride ? fullPreviewOverride!.truncated : item.truncated);
	let loadedStats = $derived(
		countLoadedPreviewRecords(activeContent, item.fileType, activeTruncated)
	);
	let totalLoadedRows = $derived(loadedStats.loadedRows);
	let totalPages = $derived(Math.max(1, Math.ceil(totalLoadedRows / pageSize)));
	let safePage = $derived(Math.min(currentPage, totalPages - 1));
	let rowOffset = $derived(safePage * pageSize);
	let pageStartRow = $derived(totalLoadedRows === 0 ? 0 : rowOffset + 1);
	let pageEndRow = $derived(Math.min(totalLoadedRows, rowOffset + pageSize));

	let isRenaming = $state(false);
	let renameDraft = $state('');
	let renameBusy = $state(false);
	let renameError = $state<string | null>(null);
	let renameInputEl: HTMLInputElement | null = $state(null);
	let lastPathSeen: string | null = null;
	let lastContentSignature: string | null = null;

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

	$effect(() => {
		const sig = computeContentSignature(item);
		if (item.relativePath !== lastPathSeen) {
			const prevPath = lastPathSeen;
			lastPathSeen = item.relativePath;
			isRenaming = false;
			renameError = null;
			// Preserve active Raw/Render tab, pagination, and loaded full content when only renamed in-place
			if (sig !== lastContentSignature) {
				lastContentSignature = sig;
				expanded = true;
				previewTab = 'render';
				currentPage = 0;
				fullPreviewOverride = null;
			} else {
				const loaded = untrack(() => fullPreviewOverride);
				if (loaded && loaded.relativePath === prevPath) {
					fullPreviewOverride = { ...loaded, relativePath: item.relativePath };
				}
			}
		} else if (sig !== lastContentSignature) {
			lastContentSignature = sig;
			expanded = true;
			previewTab = 'render';
			currentPage = 0;
			fullPreviewOverride = null;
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

	async function handleLoadFullPreview() {
		if (loadingFullPreview) return;
		loadingFullPreview = true;
		try {
			const res = await fetchMediaFilePreview(item.relativePath, FULL_PREVIEW_MAX_BYTES);
			fullPreviewOverride = {
				relativePath: res.relative_path,
				content: res.content,
				truncated: res.truncated
			};
			onLog?.('FILE', `Loaded full preview (${formatBytes(res.size)}) for ${item.filename}`);
			notify(
				res.truncated ? 'warning' : 'success',
				res.truncated ? 'LOADED FIRST 16 MB' : 'FULL PREVIEW LOADED',
				res.truncated
					? `${item.filename} exceeds 16 MB; showing first 16 MB.`
					: `Loaded all records of ${item.filename} (${formatBytes(res.size)}).`
			);
		} catch (err) {
			const msg = err instanceof Error ? err.message : 'Unable to load full preview';
			notify('error', 'LOAD FULL FAILED', msg);
		} finally {
			loadingFullPreview = false;
		}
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
			{#if item.recordCount !== undefined}
				<span class="cyber-badge cyber-badge-cyan">
					{item.recordCount} rec · {item.fieldCount ?? 0} cols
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

	{#if activeTruncated}
		<div class="warn-banner warn-banner-split mono">
			<div class="warn-text">
				<CyberIcon name="info" size={14} />
				<span>
					Preview slice loaded ({totalLoadedRows}{item.recordCount ? ` / ${item.recordCount}` : ''} records) of {formatBytes(item.size)} file.
				</span>
			</div>
			<button
				type="button"
				class="cyber-btn btn-compact load-full-btn"
				disabled={loadingFullPreview}
				onclick={handleLoadFullPreview}
			>
				<CyberIcon name="layers" size={13} />
				<span>
					{loadingFullPreview
						? 'Loading all records...'
						: `Load All Records (${formatBytes(item.size)})`}
				</span>
			</button>
		</div>
	{/if}

	{#if expanded && previewTab === 'render' && totalLoadedRows > 100}
		<div class="preview-pag-bar mono">
			<span class="pag-summary">
				Rows <strong>{pageStartRow}–{pageEndRow}</strong> of <strong>{totalLoadedRows}</strong> loaded
				{#if item.recordCount && item.recordCount > totalLoadedRows}
					({item.recordCount} total in file)
				{/if}
			</span>

			<div class="pag-controls">
				<div class="page-size-pills" role="group" aria-label="Rows per preview page">
					{#each [100, 250, 500, 1000] as sizeOpt (sizeOpt)}
						<button
							type="button"
							class="pg-pill"
							class:active={pageSize === sizeOpt}
							onclick={() => setPageSize(sizeOpt)}
						>
							{sizeOpt}
						</button>
					{/each}
				</div>

				{#if totalPages > 1}
					<div class="page-nav-btns">
						<button
							type="button"
							class="cyber-btn cyber-btn-ghost btn-compact"
							disabled={safePage === 0}
							onclick={() => (currentPage = 0)}
						>
							First
						</button>
						<button
							type="button"
							class="cyber-btn cyber-btn-ghost btn-compact"
							disabled={safePage === 0}
							onclick={() => (currentPage = Math.max(0, safePage - 1))}
						>
							<CyberIcon name="chevron-left" size={13} />
							<span>Prev</span>
						</button>
						<span class="page-indicator">{safePage + 1} / {totalPages}</span>
						<button
							type="button"
							class="cyber-btn cyber-btn-ghost btn-compact"
							disabled={safePage >= totalPages - 1}
							onclick={() => (currentPage = Math.min(totalPages - 1, safePage + 1))}
						>
							<span>Next</span>
							<CyberIcon name="chevron-right" size={13} />
						</button>
						<button
							type="button"
							class="cyber-btn cyber-btn-ghost btn-compact"
							disabled={safePage >= totalPages - 1}
							onclick={() => (currentPage = totalPages - 1)}
						>
							Last
						</button>
					</div>
				{/if}
			</div>
		</div>
	{/if}

	{#if expanded}
		<div class="merged-stage">
			{#if previewTab === 'raw'}
				<pre class="code-dump mono">{activeContent || '// Empty file'}</pre>
			{:else}
				<iframe
					title={`Merged preview for ${item.relativePath}`}
					class="merged-iframe"
					sandbox=""
					srcdoc={buildPreviewSrcDoc(activeContent, previewDark, item.fileType, activeTruncated, {
						rowOffset,
						maxRows: pageSize,
						maxTreeItems: pageSize
					})}
				></iframe>
			{/if}
		</div>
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

	.warn-banner-split {
		justify-content: space-between;
		flex-wrap: wrap;
	}

	.warn-text {
		display: flex;
		align-items: center;
		gap: 0.45rem;
	}

	.load-full-btn {
		flex-shrink: 0;
	}

	.preview-pag-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.45rem 0.75rem;
		padding: 0.45rem 0.95rem;
		background: var(--bg-subpanel);
		border-bottom: 1px solid var(--border-subtle);
		font-size: 0.7rem;
		color: var(--text-secondary);
	}

	.pag-controls,
	.page-nav-btns {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.32rem;
	}

	.page-size-pills {
		display: inline-flex;
		padding: 2px;
		border-radius: 6px;
		border: 1px solid var(--border-dim);
		background: var(--bg-input);
		gap: 2px;
	}

	.pg-pill {
		padding: 0.16rem 0.45rem;
		border-radius: 4px;
		border: none;
		background: transparent;
		color: var(--text-secondary);
		font-family: var(--font-mono);
		font-size: 0.67rem;
		font-weight: 600;
		cursor: pointer;
	}

	.pg-pill.active {
		background: linear-gradient(135deg, #0284c7, #2563eb);
		color: #ffffff;
	}

	.page-indicator {
		padding: 0 0.35rem;
		font-weight: 700;
		color: var(--text-heading);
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
