<script lang="ts">
	import { onDestroy, untrack } from 'svelte';
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import PreviewPaginationBar from '#lib/components/PreviewPaginationBar.svelte';
	import PreviewProgressBar from '#lib/components/PreviewProgressBar.svelte';
	import {
		formatBytes,
		parsePreviewDataset,
		readLocalFileForPreview,
		renderParsedPreviewSrcDoc,
		type AttachedFileItem,
		type ParsedPreviewDataset,
		type PreviewLoadProgress
	} from '#lib/utils/attackHelpers.ts';

	type CardTab = 'render' | 'raw' | 'hex';

	interface Props {
		files: AttachedFileItem[];
		selectedFileId: string | null;
		theme?: 'dark' | 'light';
		onSelectFile: (id: string | null) => void;
		onEnsurePrepared?: (ids: string[]) => void;
	}

	let {
		files,
		selectedFileId = null,
		theme = 'dark',
		onSelectFile,
		onEnsurePrepared
	}: Props = $props();

	const PAGE_SIZE = 10;
	const LOCAL_FULL_PREVIEW_MAX_BYTES = 32 * 1024 * 1024;
	const RAW_DOM_SLICE_CHARS = 512 * 1024;

	let viewScope = $state<'all' | 'single'>('all');
	let canvasOverride: boolean | null = $state(null);
	let lastThemeProp: 'dark' | 'light' = untrack(() => theme);
	let previewDark = $derived(canvasOverride ?? theme === 'dark');
	let tallStage = $state(false);
	let visibleLimit = $state(PAGE_SIZE);
	let cardTabs = $state<Record<string, CardTab>>({});
	let cardPageSizes = $state<Record<string, number>>({});
	let cardPages = $state<Record<string, number>>({});
	let cardRawLimits = $state<Record<string, number>>({});

	let fullCardOverrides = $state<
		Record<string, { content: string; truncated: boolean; loadedBytes: number }>
	>({});
	let cardLoadingProgress = $state<Record<string, PreviewLoadProgress>>({});
	let cardErrors = $state<Record<string, string>>({});
	let cardCancelled = $state<Record<string, boolean>>({});
	const cardAbortControllers = new Map<string, AbortController>();
	const autoExpandedIds = new Set<string>();
	let prevSelectedId: string | null = null;

	onDestroy(() => {
		for (const ctrl of cardAbortControllers.values()) {
			ctrl.abort();
		}
		cardAbortControllers.clear();
	});

	$effect(() => {
		if (theme !== lastThemeProp) {
			lastThemeProp = theme;
			canvasOverride = null;
		}
	});

	$effect(() => {
		if (files.length <= PAGE_SIZE) {
			visibleLimit = PAGE_SIZE;
		}
	});

	// Switch to single-file view only when user explicitly focuses a specific file
	$effect(() => {
		if (selectedFileId && selectedFileId !== prevSelectedId) {
			viewScope = 'single';
		}
		prevSelectedId = selectedFileId;
	});

	let activeSingleIndex = $derived.by(() => {
		if (files.length === 0) return -1;
		if (selectedFileId) {
			const idx = files.findIndex((f) => f.id === selectedFileId);
			if (idx >= 0) return idx;
		}
		return 0;
	});

	let activeSingleFile = $derived(
		activeSingleIndex >= 0 ? (files[activeSingleIndex] ?? null) : null
	);

	let visibleAllFiles = $derived(files.slice(0, visibleLimit));
	let renderedItems = $derived(
		viewScope === 'single' && activeSingleFile ? [activeSingleFile] : visibleAllFiles
	);
	let parsedById = $derived.by(() => {
		const out: Record<string, ParsedPreviewDataset> = {};
		for (const item of renderedItems) {
			if (item.status !== 'ready') continue;
			const override = fullCardOverrides[item.id];
			const text = override ? override.content : item.previewText;
			const trunc = override ? override.truncated : Boolean(item.previewTruncated);
			out[item.id] = parsePreviewDataset(text, item.analysis.formatKind, trunc);
		}
		return out;
	});

	// Clean up per-card caches & abort controllers when files are removed
	$effect(() => {
		const activeIds = new Set(files.map((f) => f.id));
		for (const [id, ctrl] of cardAbortControllers.entries()) {
			if (!activeIds.has(id)) {
				ctrl.abort();
				cardAbortControllers.delete(id);
			}
		}
		for (const id of autoExpandedIds) {
			if (!activeIds.has(id)) autoExpandedIds.delete(id);
		}
	});

	// Lazily trigger file reading & preview preparation ONLY for items currently visible in preview DOM
	$effect(() => {
		const unreadyIds = renderedItems
			.filter((item) => item.status === 'queued')
			.map((item) => item.id);

		if (unreadyIds.length > 0) {
			onEnsurePrepared?.(unreadyIds);
		}
	});

	// Auto-expand local truncated files up to 32 MB with progress bar when ready
	$effect(() => {
		for (const item of renderedItems) {
			if (
				item.status === 'ready' &&
				item.previewTruncated &&
				item.size <= LOCAL_FULL_PREVIEW_MAX_BYTES &&
				!autoExpandedIds.has(item.id)
			) {
				autoExpandedIds.add(item.id);
				queueMicrotask(() => {
					void loadFullCard(item);
				});
			}
		}
	});

	async function loadFullCard(item: AttachedFileItem) {
		if (cardAbortControllers.has(item.id)) return;
		const controller = new AbortController();
		cardAbortControllers.set(item.id, controller);

		const nextCancel = { ...cardCancelled };
		delete nextCancel[item.id];
		cardCancelled = nextCancel;

		const nextErr = { ...cardErrors };
		delete nextErr[item.id];
		cardErrors = nextErr;

		cardLoadingProgress = {
			...cardLoadingProgress,
			[item.id]: {
				loadedBytes: 0,
				totalBytes: Math.min(item.size, LOCAL_FULL_PREVIEW_MAX_BYTES),
				percent: 0,
				phase: 'downloading'
			}
		};

		try {
			const res = await readLocalFileForPreview(item.file, LOCAL_FULL_PREVIEW_MAX_BYTES, {
				signal: controller.signal,
				onProgress: (prog) => {
					cardLoadingProgress = { ...cardLoadingProgress, [item.id]: prog };
				}
			});
			if (!files.some((f) => f.id === item.id)) return;
			fullCardOverrides = {
				...fullCardOverrides,
				[item.id]: {
					content: res.content,
					truncated: res.truncated,
					loadedBytes: res.loadedBytes
				}
			};
			cardPages = { ...cardPages, [item.id]: 0 };
		} catch (err) {
			if (err instanceof DOMException && err.name === 'AbortError') {
				cardCancelled = { ...cardCancelled, [item.id]: true };
				return;
			}
			const msg = err instanceof Error ? err.message : 'Unable to read full file';
			cardErrors = { ...cardErrors, [item.id]: msg };
		} finally {
			cardAbortControllers.delete(item.id);
			const nextProg = { ...cardLoadingProgress };
			delete nextProg[item.id];
			cardLoadingProgress = nextProg;
		}
	}

	function cancelCardLoad(id: string) {
		cardAbortControllers.get(id)?.abort();
	}

	function getCardTab(item: AttachedFileItem): CardTab {
		return cardTabs[item.id] ?? (item.analysis.isBinaryLikely ? 'hex' : 'render');
	}

	function setCardTab(id: string, tab: CardTab) {
		cardTabs = { ...cardTabs, [id]: tab };
	}

	function stepFile(delta: number) {
		if (files.length === 0) return;
		const baseIdx = activeSingleIndex < 0 ? 0 : activeSingleIndex;
		const nextIdx = (baseIdx + delta + files.length) % files.length;
		const target = files[nextIdx];
		if (target) {
			onSelectFile(target.id);
		}
	}
</script>

{#snippet previewCard(item: AttachedFileItem, index: number)}
	{@const activeTab = getCardTab(item)}
	{@const override = fullCardOverrides[item.id]}
	{@const activeText = override ? override.content : item.previewText}
	{@const activeTruncated = override ? override.truncated : Boolean(item.previewTruncated)}
	{@const activeLoadedBytes = override
		? override.loadedBytes
		: activeTruncated
			? Math.min(item.size, 4 * 1024 * 1024)
			: item.size}
	{@const loadingProg = cardLoadingProgress[item.id]}
	{@const cardError = cardErrors[item.id]}
	{@const wasCancelled = Boolean(cardCancelled[item.id])}
	{@const dataset = parsedById[item.id]}
	{@const pageSize = cardPageSizes[item.id] ?? 250}
	{@const currentPage = cardPages[item.id] ?? 0}
	{@const totalLoadedRows = dataset?.loadedRows ?? 0}
	{@const totalPages = Math.max(1, Math.ceil(totalLoadedRows / pageSize))}
	{@const safePage = Math.min(currentPage, totalPages - 1)}
	{@const rowOffset = safePage * pageSize}
	{@const rawLimit = cardRawLimits[item.id] ?? RAW_DOM_SLICE_CHARS}
	{@const isRawClipped = activeText.length > rawLimit}
	{@const visibleRawText = isRawClipped ? activeText.slice(0, rawLimit) : activeText}
	<article
		class="preview-card"
		class:preview-card-single={viewScope === 'single'}
		class:preview-card-tall={tallStage}
	>
		<header class="card-head">
			<div class="card-identity">
				<span class="index-badge mono">#{String(index + 1).padStart(2, '0')}</span>
				<span
					class="ext-chip mono"
					class:ext-csv={item.extension === 'CSV'}
					class:ext-json={item.extension !== 'CSV'}
				>
					{item.extension}
				</span>
				<span class="card-filename mono" title={item.name}>{item.name}</span>
			</div>

			<div class="card-meta-actions">
				<span
					class="cyber-badge"
					class:cyber-badge-csv={item.analysis.formatKind === 'csv' && item.analysis.valid}
					class:cyber-badge-json={item.analysis.formatKind === 'json' && item.analysis.valid}
				>
					{item.analysis.formatLabel}
				</span>
				<span class="meta-size mono">{formatBytes(item.size)}</span>

				<div class="subtab-group" role="group" aria-label={`Preview format for ${item.name}`}>
					{#if !item.analysis.isBinaryLikely}
						<button
							type="button"
							class="subtab"
							class:active={activeTab === 'render'}
							onclick={() => setCardTab(item.id, 'render')}
						>
							{item.analysis.formatKind === 'csv' ? 'Table' : 'Structured'}
						</button>
						<button
							type="button"
							class="subtab"
							class:active={activeTab === 'raw'}
							onclick={() => setCardTab(item.id, 'raw')}
						>
							Raw
						</button>
					{/if}
					{#if item.hexPreview}
						<button
							type="button"
							class="subtab"
							class:active={activeTab === 'hex'}
							onclick={() => setCardTab(item.id, 'hex')}
						>
							Hex
						</button>
					{/if}
				</div>
			</div>
		</header>

		<div class="card-stage">
			{#if item.status === 'queued' || item.status === 'analyzing'}
				<PreviewProgressBar
					mode="loading"
					indeterminate={true}
					title={item.status === 'analyzing'
						? `Reading & inspecting ${item.name}...`
						: `Queued for preview (${item.name})...`}
					detail={`Preparing schema, record count, and table preview (${formatBytes(item.size)})`}
				/>
			{:else}
				{#if loadingProg}
					<PreviewProgressBar
						mode="loading"
						percent={loadingProg.percent}
						title={loadingProg.phase === 'parsing'
							? `Decoding complete text for ${item.name}...`
							: `Reading full local file (${item.name})...`}
						loadedBytes={loadingProg.loadedBytes}
						totalBytes={loadingProg.totalBytes}
						loadedRecords={totalLoadedRows > 0 ? totalLoadedRows : undefined}
						cancelActionLabel="Cancel"
						onCancelAction={() => cancelCardLoad(item.id)}
					/>
				{:else if cardError}
					<PreviewProgressBar
						mode="error"
						percent={item.size > 0 ? Math.round((activeLoadedBytes / item.size) * 100) : 0}
						title={`Failed loading full preview: ${cardError}`}
						detail="Upload & Merge will still process the full file on the Rust server."
						loadedBytes={activeLoadedBytes}
						totalBytes={item.size}
						loadedRecords={totalLoadedRows > 0 ? totalLoadedRows : undefined}
						primaryActionLabel="Retry Full Load"
						onPrimaryAction={() => loadFullCard(item)}
					/>
				{:else if dataset?.parseError}
					<PreviewProgressBar
						mode={activeTruncated ? 'partial' : 'error'}
						percent={item.size > 0 ? Math.round((activeLoadedBytes / item.size) * 100) : 0}
						title={activeTruncated
							? `Preview slice truncated (${formatBytes(item.size)} total)`
							: `Dataset parse warning: ${dataset.parseError}`}
						detail={dataset.parseError}
						loadedBytes={activeLoadedBytes}
						totalBytes={item.size}
						loadedRecords={totalLoadedRows > 0 ? totalLoadedRows : undefined}
						primaryActionLabel={activeTruncated && item.size <= LOCAL_FULL_PREVIEW_MAX_BYTES
							? 'Load Full File'
							: undefined}
						onPrimaryAction={() => loadFullCard(item)}
					/>
				{:else if activeTruncated}
					{@const pctLoaded = item.size > 0 ? Math.round((activeLoadedBytes / item.size) * 100) : 0}
					{@const exceedsCap = item.size > LOCAL_FULL_PREVIEW_MAX_BYTES}
					<PreviewProgressBar
						mode="partial"
						percent={pctLoaded}
						title={wasCancelled
							? `Full preview read paused at ${pctLoaded}%`
							: exceedsCap
								? `Exceeds 32 MB local preview cap (${formatBytes(item.size)})`
								: `Showing initial preview slice (${totalLoadedRows} records)`}
						detail={exceedsCap
							? 'Rust backend will still upload and merge 100% of this file.'
							: 'Load up to 32 MB locally for full row inspection.'}
						loadedBytes={activeLoadedBytes}
						totalBytes={item.size}
						loadedRecords={totalLoadedRows > 0 ? totalLoadedRows : undefined}
						primaryActionLabel={exceedsCap && activeLoadedBytes >= LOCAL_FULL_PREVIEW_MAX_BYTES
							? undefined
							: exceedsCap
								? 'Load First 32 MB'
								: 'Load Full File'}
						onPrimaryAction={() => loadFullCard(item)}
					/>
				{/if}

				{#if activeTab === 'hex' || item.analysis.isBinaryLikely}
					<pre class="code-dump mono">{item.hexPreview || '// Invalid binary content'}</pre>
				{:else if activeTab === 'raw'}
					{#if isRawClipped}
						<div class="raw-slice-bar mono">
							<span>
								Showing first {formatBytes(rawLimit)} of {formatBytes(activeText.length)}
							</span>
							<button
								type="button"
								class="cyber-btn btn-compact"
								onclick={() =>
									(cardRawLimits = {
										...cardRawLimits,
										[item.id]: rawLimit + RAW_DOM_SLICE_CHARS
									})}
							>
								Show +{formatBytes(RAW_DOM_SLICE_CHARS)}
							</button>
						</div>
					{/if}
					<pre class="code-dump mono">{visibleRawText || '// Empty file'}</pre>
				{:else}
					{#if dataset}
						<PreviewPaginationBar
							{totalLoadedRows}
							{pageSize}
							{currentPage}
							onChangePageSize={(nextSize) => {
								cardPageSizes = { ...cardPageSizes, [item.id]: nextSize };
								cardPages = { ...cardPages, [item.id]: 0 };
							}}
							onChangePage={(nextPage) => {
								cardPages = { ...cardPages, [item.id]: nextPage };
							}}
						/>
						<iframe
							title={`Sandboxed CSV/JSON preview for ${item.name}`}
							class="markup-frame"
							loading="lazy"
							sandbox=""
							srcdoc={renderParsedPreviewSrcDoc(dataset, previewDark, {
								rowOffset,
								maxRows: pageSize,
								maxTreeItems: pageSize
							})}
						></iframe>
					{/if}
				{/if}
			{/if}
		</div>
	</article>
{/snippet}

<section class="cyber-panel preview-bay" aria-labelledby="file-preview-heading">
	<header class="cyber-panel-header">
		<div class="header-title-wrap">
			<div class="terminal-label" id="file-preview-heading">
				<CyberIcon name="eye" size={16} />
				<span>CSV &amp; JSON Preview Feed</span>
			</div>
			<span class="cyber-badge cyber-badge-cyan">
				{#if viewScope === 'all' && files.length > visibleLimit}
					{visibleAllFiles.length} / {files.length} Loaded
				{:else}
					{files.length} {files.length === 1 ? 'Dataset' : 'Datasets'}
				{/if}
			</span>
		</div>

		<div class="header-controls">
			<div class="scope-tabs" role="tablist" aria-label="File preview scope">
				<button
					type="button"
					role="tab"
					aria-selected={viewScope === 'all'}
					class="scope-tab"
					class:active={viewScope === 'all'}
					onclick={() => {
						viewScope = 'all';
						onSelectFile(null);
					}}
				>
					<CyberIcon name="grid" size={13} />
					<span>All ({files.length})</span>
				</button>
				<button
					type="button"
					role="tab"
					aria-selected={viewScope === 'single'}
					class="scope-tab"
					class:active={viewScope === 'single'}
					disabled={files.length === 0}
					onclick={() => {
						viewScope = 'single';
						if (!selectedFileId && files[0]) {
							onSelectFile(files[0].id);
						}
					}}
				>
					<CyberIcon name="eye" size={13} />
					<span>Focus</span>
				</button>
			</div>

			<button
				type="button"
				class="cyber-btn cyber-btn-ghost btn-compact"
				onclick={() => (tallStage = !tallStage)}
				title="Toggle compact or tall preview stage height"
			>
				{tallStage ? 'Compact Height' : 'Tall Height'}
			</button>

			<button
				type="button"
				class="cyber-btn cyber-btn-ghost btn-compact"
				onclick={() => (canvasOverride = !previewDark)}
				title="Toggle preview canvas background"
			>
				{previewDark ? 'Dark Canvas' : 'Light Canvas'}
			</button>
		</div>
	</header>

	<div class="preview-body">
		{#if files.length === 0}
			<div class="empty-preview">
				<CyberIcon name="file-code" size={20} />
				<p>
					Queue any <strong>.csv</strong> or <strong>.json</strong> file above to preview structured JSON trees, interactive CSV tables, raw source, or hex dumps.
				</p>
			</div>
		{:else if viewScope === 'single' && activeSingleFile}
			<div class="single-nav mono">
				<button
					type="button"
					class="cyber-btn btn-compact"
					disabled={files.length <= 1}
					onclick={() => stepFile(-1)}
				>
					<CyberIcon name="chevron-left" size={13} />
					<span>PREV</span>
				</button>
				<span class="nav-counter">
					FILE {activeSingleIndex + 1} OF {files.length}
				</span>
				<button
					type="button"
					class="cyber-btn btn-compact"
					disabled={files.length <= 1}
					onclick={() => stepFile(1)}
				>
					<span>NEXT</span>
					<CyberIcon name="chevron-right" size={13} />
				</button>
			</div>

			{@render previewCard(activeSingleFile, activeSingleIndex)}
		{:else}
			<div class="all-previews-feed">
				{#each visibleAllFiles as item, idx (item.id)}
					{@render previewCard(item, idx)}
				{/each}
			</div>

			{#if files.length > visibleLimit}
				<div class="pagination-bar">
					<span class="mono pag-note">
						Showing {visibleAllFiles.length} of {files.length} previews ({PAGE_SIZE} per batch for fast rendering)
					</span>
					<div class="pag-buttons">
						<button
							type="button"
							class="cyber-btn btn-compact load-more-btn"
							onclick={() => (visibleLimit += PAGE_SIZE)}
						>
							LOAD +{Math.min(PAGE_SIZE, files.length - visibleLimit)} MORE
						</button>
						<button
							type="button"
							class="cyber-btn cyber-btn-primary btn-compact"
							onclick={() => (visibleLimit = files.length)}
						>
							SHOW ALL ({files.length})
						</button>
					</div>
				</div>
			{/if}
		{/if}
	</div>
</section>

<style>
	.preview-bay {
		display: flex;
		flex-direction: column;
	}

	.header-title-wrap,
	.header-controls {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.scope-tabs {
		display: inline-flex;
		padding: 3px;
		border-radius: var(--radius-sm);
		background: var(--bg-input);
		border: 1px solid var(--border-dim);
		gap: 3px;
	}

	.scope-tab {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		padding: 0.28rem 0.62rem;
		border-radius: 4px;
		border: 1px solid transparent;
		background: transparent;
		color: var(--text-muted);
		font-size: 0.69rem;
		font-weight: 600;
		cursor: pointer;
	}

	.scope-tab:hover:not(:disabled) {
		color: var(--text-primary);
		background: var(--bg-hover);
	}

	.scope-tab.active {
		color: #ffffff;
		background: linear-gradient(135deg, #0284c7, #2563eb);
		border-color: rgba(56, 189, 248, 0.75);
	}

	.scope-tab:disabled {
		opacity: 0.45;
		cursor: not-allowed;
	}

	.btn-compact {
		padding: 0.28rem 0.58rem;
		font-size: 0.69rem;
	}

	.preview-body {
		padding: 1rem;
		display: flex;
		flex-direction: column;
		gap: 0.85rem;
	}

	.empty-preview {
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		text-align: center;
		gap: 0.65rem;
		padding: 2rem 1rem;
		border-radius: var(--radius-md);
		border: 1px dashed var(--border-dim);
		background: var(--bg-subpanel);
		color: var(--text-muted);
		font-size: 0.77rem;
	}

	.empty-preview p {
		margin: 0;
		max-width: 58ch;
		line-height: 1.5;
	}

	.single-nav {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
		padding: 0.45rem 0.65rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-dim);
		font-size: 0.72rem;
		color: var(--text-secondary);
	}

	.nav-counter {
		font-weight: 700;
		color: var(--cyber-cyan);
	}

	.all-previews-feed {
		display: flex;
		flex-direction: column;
		gap: 0.9rem;
	}

	.preview-card {
		border-radius: var(--radius-md);
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
		overflow: hidden;
		display: flex;
		flex-direction: column;
	}

	.card-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.5rem;
		padding: 0.55rem 0.75rem;
		background: var(--bg-subheader);
		border-bottom: 1px solid var(--border-subtle);
	}

	.card-identity {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		min-width: 0;
		flex: 1 1 200px;
	}

	.index-badge {
		font-size: 0.67rem;
		font-weight: 700;
		color: var(--cyber-cyan);
	}

	.ext-chip {
		padding: 0.16rem 0.45rem;
		border-radius: 5px;
		font-size: 0.65rem;
		font-weight: 700;
		background: var(--badge-cyan-bg);
		border: 1px solid var(--badge-cyan-border);
		color: var(--badge-cyan-text);
		flex-shrink: 0;
	}

	.ext-chip.ext-csv {
		background: var(--csv-bg);
		border-color: var(--csv-border);
		color: var(--csv-accent);
	}

	.ext-chip.ext-json {
		background: var(--json-bg);
		border-color: var(--json-border);
		color: var(--json-accent);
	}

	.card-filename {
		font-size: 0.76rem;
		font-weight: 600;
		color: var(--text-primary);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		min-width: 0;
	}

	.card-meta-actions {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.meta-size {
		font-size: 0.68rem;
		color: var(--text-muted);
	}

	.subtab-group {
		display: inline-flex;
		padding: 2px;
		border-radius: 5px;
		border: 1px solid var(--border-dim);
		background: var(--bg-input);
		gap: 2px;
	}

	.subtab {
		padding: 0.2rem 0.52rem;
		border-radius: 4px;
		border: none;
		background: transparent;
		color: var(--text-muted);
		font-family: var(--font-sans);
		font-size: 0.68rem;
		font-weight: 600;
		cursor: pointer;
	}

	.subtab.active {
		background: linear-gradient(135deg, #0284c7, #2563eb);
		color: #ffffff;
	}

	.card-stage {
		background: var(--bg-input);
	}

	.raw-slice-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.45rem;
		padding: 0.42rem 0.8rem;
		background: var(--bg-subpanel);
		border-bottom: 1px solid var(--border-subtle);
		font-size: 0.69rem;
		color: var(--text-secondary);
	}

	.markup-frame {
		display: block;
		width: 100%;
		height: 300px;
		border: none;
		background: var(--bg-input);
	}

	.preview-card-single .markup-frame,
	.preview-card-tall .markup-frame {
		height: 460px;
	}

	.preview-card-single.preview-card-tall .markup-frame {
		height: 580px;
	}

	.code-dump {
		margin: 0;
		padding: 0.85rem 1rem;
		max-height: 320px;
		overflow: auto;
		font-size: 0.74rem;
		line-height: 1.55;
		color: var(--text-primary);
		white-space: pre-wrap;
		word-break: break-word;
	}

	.preview-card-single .code-dump,
	.preview-card-tall .code-dump {
		max-height: 480px;
	}

	.pagination-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.5rem;
		padding: 0.65rem 0.85rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
	}

	.pag-note {
		font-size: 0.72rem;
		color: var(--text-secondary);
	}

	.pag-buttons {
		display: flex;
		align-items: center;
		gap: 0.45rem;
	}

	@media (max-width: 640px) {
		.preview-body {
			padding: 0.8rem;
		}
		.scope-tabs {
			width: 100%;
			display: grid;
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		.scope-tab {
			justify-content: center;
		}
	}
</style>
