<script lang="ts">
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import {
		buildPreviewSrcDoc,
		formatBytes,
		type AttachedFileItem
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

	const PAGE_SIZE = 5;

	let viewScope: 'all' | 'single' = $state('all');
	let previewDark = $state(true);
	let allowScripts = $state(false);
	let visibleLimit = $state(PAGE_SIZE);
	let cardTabs = $state<Record<string, CardTab>>({});
	let imageDims = $state<Record<string, string>>({});
	let loadedFonts = $state<Record<string, string>>({});
	let lastSyncedTheme: 'dark' | 'light' | null = null;
	let prevSelectedId: string | null = null;

	$effect(() => {
		if (theme !== lastSyncedTheme) {
			lastSyncedTheme = theme;
			previewDark = theme === 'dark';
		}
	});

	$effect(() => {
		if (files.length <= PAGE_SIZE) {
			visibleLimit = PAGE_SIZE;
		}
	});

	// Load uploaded web fonts safely via FontFace API
	$effect(() => {
		if (typeof FontFace === 'undefined' || typeof document === 'undefined') return;
		for (const item of files) {
			if (
				item.previewKind === 'font' &&
				item.objectUrl &&
				item.objectUrl.startsWith('blob:') &&
				!loadedFonts[item.id]
			) {
				const safeFamily = `JutakFont_${item.id.replace(/[^a-zA-Z0-9_-]/g, '_')}`;
				const face = new FontFace(safeFamily, `url(${item.objectUrl})`);
				face
					.load()
					.then((loaded) => {
						document.fonts.add(loaded);
						loadedFonts = { ...loadedFonts, [item.id]: safeFamily };
					})
					.catch(() => {
						// Fallback handled gracefully by hex dump / default font
					});
			}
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

	// Lazily trigger file reading & preview preparation ONLY for items currently visible in preview DOM
	$effect(() => {
		const targetItems =
			viewScope === 'single' && activeSingleFile ? [activeSingleFile] : visibleAllFiles;
		const unreadyIds = targetItems
			.filter((item) => item.status === 'queued')
			.map((item) => item.id);

		if (unreadyIds.length > 0) {
			onEnsurePrepared?.(unreadyIds);
		}
	});

	function getCardTab(item: AttachedFileItem): CardTab {
		return cardTabs[item.id] ?? (item.previewKind === 'binary' ? 'hex' : 'render');
	}

	function setCardTab(id: string, tab: CardTab) {
		cardTabs = { ...cardTabs, [id]: tab };
	}

	function handleImageLoad(id: string, event: Event) {
		const img = event.currentTarget as HTMLImageElement;
		if (img.naturalWidth && img.naturalHeight) {
			imageDims = { ...imageDims, [id]: `${img.naturalWidth}×${img.naturalHeight}px` };
		}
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

	function isTextBased(item: AttachedFileItem): boolean {
		return item.previewKind === 'markup' || item.previewKind === 'data-text';
	}
</script>

{#snippet previewCard(item: AttachedFileItem, index: number)}
	{@const activeTab = getCardTab(item)}
	{@const textFile = isTextBased(item)}
	<article class="preview-card" class:preview-card-single={viewScope === 'single'}>
		<header class="card-head">
			<div class="card-identity">
				<span class="index-badge mono">#{String(index + 1).padStart(2, '0')}</span>
				<span class="ext-chip mono">{item.extension}</span>
				<span class="card-filename mono" title={item.name}>{item.name}</span>
			</div>

			<div class="card-meta-actions">
				<span class="cyber-badge">{item.analysis.formatLabel}</span>
				<span class="meta-size mono">{formatBytes(item.size)}</span>
				{#if imageDims[item.id]}
					<span class="cyber-badge cyber-badge-cyan">{imageDims[item.id]}</span>
				{/if}

				<div class="subtab-group" role="group" aria-label={`Preview format for ${item.name}`}>
					{#if item.previewKind !== 'binary'}
						<button
							type="button"
							class="subtab mono"
							class:active={activeTab === 'render'}
							onclick={() => setCardTab(item.id, 'render')}
						>
							RENDER
						</button>
					{/if}
					{#if textFile}
						<button
							type="button"
							class="subtab mono"
							class:active={activeTab === 'raw'}
							onclick={() => setCardTab(item.id, 'raw')}
						>
							RAW
						</button>
					{/if}
					{#if item.hexPreview}
						<button
							type="button"
							class="subtab mono"
							class:active={activeTab === 'hex'}
							onclick={() => setCardTab(item.id, 'hex')}
						>
							HEX
						</button>
					{/if}
				</div>
			</div>
		</header>

		<div class="card-stage">
			{#if item.status === 'queued' || item.status === 'analyzing'}
				<div class="stage-placeholder mono">
					&gt;_ Reading &amp; building preview on demand for {item.name}...
				</div>
			{:else if activeTab === 'hex'}
				<pre class="code-dump mono">{item.hexPreview || '// Empty binary buffer (0 bytes)'}</pre>
			{:else if activeTab === 'raw' && textFile}
				<pre class="code-dump mono">{item.previewText || '// Empty text file'}</pre>
			{:else if item.previewKind === 'image' && item.objectUrl}
				<div class="media-stage" class:media-light={!previewDark}>
					<img
						src={item.objectUrl}
						alt={item.name}
						loading="lazy"
						class="image-preview"
						onload={(e) => handleImageLoad(item.id, e)}
					/>
				</div>
			{:else if item.previewKind === 'font' && item.objectUrl}
				<div
					class="font-specimen"
					class:media-light={!previewDark}
					style={loadedFonts[item.id] ? `font-family: '${loadedFonts[item.id]}', sans-serif;` : ''}
				>
					<div class="font-badge mono">
						WEB FONT SPECIMEN · {loadedFonts[item.id] ? 'LOADED' : 'LOADING...'}
					</div>
					<p class="font-display">Aa Bb Cc Dd Ee Ff Gg 0123456789</p>
					<p class="font-sample">
						The quick brown fox jumps over the lazy dog. Modern Cyberpunk Blue Terminal.
					</p>
				</div>
			{:else if item.previewKind === 'pdf' && item.objectUrl}
				<iframe
					title={`PDF preview for ${item.name}`}
					src={item.objectUrl}
					loading="lazy"
					class="pdf-frame"
				></iframe>
			{:else if item.previewKind === 'audio' && item.objectUrl}
				<div class="media-stage">
					<audio controls src={item.objectUrl} class="audio-player"></audio>
				</div>
			{:else if item.previewKind === 'video' && item.objectUrl}
				<div class="media-stage">
					<!-- svelte-ignore a11y_media_has_caption -->
					<video controls src={item.objectUrl} class="video-player"></video>
				</div>
			{:else if textFile}
				<iframe
					title={`Sandboxed preview for ${item.name}`}
					class="markup-frame"
					loading="lazy"
					sandbox={allowScripts ? 'allow-scripts allow-forms' : ''}
					srcdoc={buildPreviewSrcDoc(item.previewText, previewDark, item.analysis.formatKind)}
				></iframe>
			{:else}
				<pre class="code-dump mono">{item.hexPreview || '// Binary file preview unavailable'}</pre>
			{/if}
		</div>
	</article>
{/snippet}

<section class="cyber-panel preview-bay" aria-labelledby="file-preview-heading">
	<header class="cyber-panel-header">
		<div class="header-title-wrap">
			<div class="terminal-label" id="file-preview-heading">
				<CyberIcon name="eye" size={15} />
				<span>02 // UNIVERSAL_FILE_PREVIEW</span>
			</div>
			<span class="cyber-badge cyber-badge-cyan">
				{#if viewScope === 'all' && files.length > visibleLimit}
					{visibleAllFiles.length} / {files.length} LOADED
				{:else}
					{files.length} {files.length === 1 ? 'RESULT' : 'RESULTS'}
				{/if}
			</span>
		</div>

		<div class="header-controls">
			<div class="scope-tabs" role="tablist" aria-label="File preview scope">
				<button
					type="button"
					role="tab"
					aria-selected={viewScope === 'all'}
					class="scope-tab mono"
					class:active={viewScope === 'all'}
					onclick={() => {
						viewScope = 'all';
						onSelectFile(null);
					}}
				>
					<CyberIcon name="grid" size={13} />
					<span>ALL FILES ({files.length})</span>
				</button>
				<button
					type="button"
					role="tab"
					aria-selected={viewScope === 'single'}
					class="scope-tab mono"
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
					<span>SINGLE FOCUS</span>
				</button>
			</div>

			<button
				type="button"
				class="cyber-btn cyber-btn-ghost btn-compact"
				onclick={() => (previewDark = !previewDark)}
				title="Toggle preview canvas background"
			>
				BG: {previewDark ? 'DARK' : 'LIGHT'}
			</button>
			<button
				type="button"
				class="cyber-btn btn-compact"
				class:btn-warn={allowScripts}
				onclick={() => (allowScripts = !allowScripts)}
				title="Enable or isolate interactive website scripts inside sandbox"
			>
				JS: {allowScripts ? 'SANDBOX ON' : 'OFF'}
			</button>
		</div>
	</header>

	<div class="preview-body">
		{#if files.length === 0}
			<div class="empty-preview mono">
				<CyberIcon name="file-code" size={20} />
				<p>
					Drop or select files above to preview all results automatically — HTML, SVG, CSV tables, Markdown, JSON, XML, YAML, CSS, JS, SQL, Images, PDF, Media, and Hex dumps.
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
						Showing {visibleAllFiles.length} of {files.length} previews (5 per batch for fast rendering)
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
		padding: 0.14rem 0.4rem;
		border-radius: 4px;
		font-size: 0.64rem;
		font-weight: 700;
		background: var(--badge-cyan-bg);
		border: 1px solid var(--badge-cyan-border);
		color: var(--badge-cyan-text);
		flex-shrink: 0;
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
		padding: 0.16rem 0.42rem;
		border-radius: 3px;
		border: none;
		background: transparent;
		color: var(--text-muted);
		font-size: 0.63rem;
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

	.stage-placeholder {
		padding: 1.25rem;
		font-size: 0.76rem;
		color: var(--text-muted);
	}

	.btn-warn {
		border-color: var(--status-warn);
		color: var(--status-warn);
	}

	.markup-frame,
	.pdf-frame {
		display: block;
		width: 100%;
		height: 340px;
		border: none;
		background: var(--bg-input);
	}

	.preview-card-single .markup-frame,
	.preview-card-single .pdf-frame {
		height: 480px;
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

	.preview-card-single .code-dump {
		max-height: 480px;
	}

	.media-stage {
		display: flex;
		align-items: center;
		justify-content: center;
		padding: 1rem;
		background: #061128;
		min-height: 160px;
	}

	.media-stage.media-light,
	.font-specimen.media-light {
		background: #f8fafc;
		color: #0f172a;
	}

	.font-specimen {
		padding: 1.25rem;
		background: #061128;
		color: #e6f4ff;
		display: flex;
		flex-direction: column;
		gap: 0.6rem;
	}

	.font-badge {
		font-size: 0.68rem;
		color: var(--cyber-cyan);
	}

	.font-display {
		margin: 0;
		font-size: 1.7rem;
		line-height: 1.25;
	}

	.font-sample {
		margin: 0;
		font-size: 1.05rem;
		opacity: 0.9;
	}

	.image-preview {
		max-width: 100%;
		max-height: 280px;
		object-fit: contain;
		border-radius: 6px;
		border: 1px solid var(--border-dim);
	}

	.preview-card-single .image-preview {
		max-height: 400px;
	}

	.audio-player {
		width: 100%;
		max-width: 520px;
	}

	.video-player {
		width: 100%;
		max-height: 320px;
		border-radius: 6px;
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
