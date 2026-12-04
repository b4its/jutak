<script lang="ts">
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import {
		extractDroppedFiles,
		formatBytes,
		isAllowedCsvJsonFile,
		type AttachedFileItem,
		type DroppedFileEntry
	} from '#lib/utils/attackHelpers.ts';

	const LIST_PAGE_SIZE = 100;

	interface Props {
		files: AttachedFileItem[];
		selectedFileId?: string | null;
		loadingFileId?: string | null;
		onAddFiles: (entries: DroppedFileEntry[]) => void;
		onRemoveFile: (id: string) => void;
		onRemoveFiles?: (ids: string[]) => void;
		onClearFiles: () => void;
		onSelectFile?: (id: string | null) => void;
		onLoadToEditor?: (item: AttachedFileItem, mode: 'replace' | 'append') => void;
	}

	let {
		files,
		selectedFileId = null,
		loadingFileId = null,
		onAddFiles,
		onRemoveFile,
		onRemoveFiles,
		onClearFiles,
		onSelectFile,
		onLoadToEditor
	}: Props = $props();

	let fileInputEl: HTMLInputElement | null = $state(null);
	let isDragging = $state(false);
	let dragDepth = $state(0);
	let searchQuery = $state('');
	let listLimit = $state(LIST_PAGE_SIZE);
	let checkedIds = $state<Record<string, boolean>>({});
	let lastCheckedIndex = $state<number | null>(null);
	let pendingShiftKey = false;

	let totalBytes = $derived(files.reduce((sum, item) => sum + item.size, 0));
	let analyzingCount = $derived(files.filter((f) => f.status === 'analyzing').length);
	let filteredFiles = $derived.by(() => {
		const q = searchQuery.trim().toLowerCase();
		if (!q) return files;
		return files.filter(
			(item) =>
				item.name.toLowerCase().includes(q) ||
				item.extension.toLowerCase().includes(q) ||
				item.analysis.formatLabel.toLowerCase().includes(q)
		);
	});
	let visibleFilteredFiles = $derived(filteredFiles.slice(0, listLimit));
	let checkedList = $derived(files.filter((f) => checkedIds[f.id]).map((f) => f.id));
	let allFilteredChecked = $derived(
		filteredFiles.length > 0 && filteredFiles.every((f) => Boolean(checkedIds[f.id]))
	);

	$effect(() => {
		if (files.length <= LIST_PAGE_SIZE) {
			listLimit = LIST_PAGE_SIZE;
		}
	});

	// Prune checked IDs that no longer exist in files
	$effect(() => {
		const validSet = new Set(files.map((f) => f.id));
		let changed = false;
		const next: Record<string, boolean> = {};
		for (const [id, isChecked] of Object.entries(checkedIds)) {
			if (isChecked && validSet.has(id)) {
				next[id] = true;
			} else if (isChecked) {
				changed = true;
			}
		}
		if (changed) {
			checkedIds = next;
		}
	});

	function handleToggleCheck(id: string, index: number, event: MouseEvent) {
		const nextState = !checkedIds[id];
		const updated = { ...checkedIds };
		const useShift = event.shiftKey || pendingShiftKey;
		pendingShiftKey = false;

		if (useShift && lastCheckedIndex !== null) {
			const start = Math.min(lastCheckedIndex, index);
			const end = Math.max(lastCheckedIndex, index);
			for (let i = start; i <= end; i++) {
				const target = filteredFiles[i];
				if (target) {
					if (nextState) updated[target.id] = true;
					else delete updated[target.id];
				}
			}
		} else if (nextState) {
			updated[id] = true;
		} else {
			delete updated[id];
		}

		checkedIds = updated;
		lastCheckedIndex = index;
	}

	function handleToggleSelectAll() {
		const updated = { ...checkedIds };
		if (allFilteredChecked) {
			for (const item of filteredFiles) {
				delete updated[item.id];
			}
		} else {
			for (const item of filteredFiles) {
				updated[item.id] = true;
			}
		}
		checkedIds = updated;
	}

	function handleDeleteSelected() {
		if (checkedList.length === 0) return;
		const toDelete = [...checkedList];
		checkedIds = {};
		lastCheckedIndex = null;

		if (onRemoveFiles) {
			onRemoveFiles(toDelete);
		} else {
			for (const id of toDelete) {
				onRemoveFile(id);
			}
		}
	}

	function triggerFilePicker() {
		fileInputEl?.click();
	}

	function handleFileChange(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		if (input.files && input.files.length > 0) {
			onAddFiles(
				Array.from(input.files).map((file) => ({
					file,
					relativePath: file.webkitRelativePath || file.name
				}))
			);
			input.value = '';
		}
	}

	function handleDragEnter(event: DragEvent) {
		event.preventDefault();
		dragDepth += 1;
		isDragging = true;
	}

	function handleDragOver(event: DragEvent) {
		event.preventDefault();
		if (event.dataTransfer) {
			event.dataTransfer.dropEffect = 'copy';
		}
		isDragging = true;
	}

	function handleDragLeave(event: DragEvent) {
		event.preventDefault();
		dragDepth = Math.max(0, dragDepth - 1);
		if (dragDepth === 0) {
			isDragging = false;
		}
	}

	async function handleDrop(event: DragEvent) {
		event.preventDefault();
		dragDepth = 0;
		isDragging = false;

		if (!event.dataTransfer) return;
		const dropped = await extractDroppedFiles(event.dataTransfer);
		if (dropped.length > 0) {
			onAddFiles(dropped);
		}
	}

	function handleKeyDown(event: KeyboardEvent) {
		if (event.key === 'Enter' || event.key === ' ') {
			event.preventDefault();
			triggerFilePicker();
		}
	}
</script>

<section class="cyber-panel file-bay" aria-labelledby="file-bay-heading">
	<header class="cyber-panel-header">
		<div class="terminal-label" id="file-bay-heading">
			<CyberIcon name="upload" size={15} />
			<span>01 // FILE_INPUT_BAY</span>
		</div>
		<div class="header-meta">
			<span class="cyber-badge cyber-badge-cyan">
				{files.length} {files.length === 1 ? 'FILE' : 'FILES'}
			</span>
			{#if files.length > 0}
				<button
					type="button"
					class="cyber-btn cyber-btn-danger btn-compact"
					onclick={onClearFiles}
					title="Clear all attached files"
				>
					<CyberIcon name="trash" size={13} />
					<span>CLEAR</span>
				</button>
			{/if}
		</div>
	</header>

	<div class="file-bay-body">
		<input
			bind:this={fileInputEl}
			type="file"
			accept=".csv,.json,text/csv,application/json"
			multiple
			class="sr-only"
			aria-label="Upload CSV or JSON files"
			onchange={handleFileChange}
		/>

		<div
			role="button"
			tabindex="0"
			class="dropzone"
			class:dropzone-active={isDragging}
			aria-label="Drop files here or press Enter to select files"
			onclick={triggerFilePicker}
			onkeydown={handleKeyDown}
			ondragenter={handleDragEnter}
			ondragover={handleDragOver}
			ondragleave={handleDragLeave}
			ondrop={handleDrop}
		>
			<span class="corner tl" aria-hidden="true"></span>
			<span class="corner tr" aria-hidden="true"></span>
			<span class="corner bl" aria-hidden="true"></span>
			<span class="corner br" aria-hidden="true"></span>

			<div class="drop-icon-wrap" aria-hidden="true">
				<CyberIcon name="upload" size={24} />
			</div>

			<div class="drop-copy">
				<p class="drop-title">
					{#if isDragging}
						RELEASE TO INGEST PAYLOAD FILES
					{:else}
						DROP FILES HERE OR <span class="highlight">CLICK TO BROWSE</span>
					{/if}
				</p>
				<p class="drop-subtitle mono">
					UNLIMITED MULTI-FILE &amp; FOLDER DROP · ONLY CSV (.csv) &amp; JSON (.json) ALLOWED
				</p>
			</div>

			<div class="drop-cta">
				<span class="cyber-btn cyber-btn-primary">
					<CyberIcon name="plus" size={14} />
					<span>SELECT FILES</span>
				</span>
			</div>
		</div>

		{#if files.length > 0}
			<div class="queue-header mono">
				<span>
					UPLOADED LIST ({files.length})
					{#if analyzingCount > 0}
						· ANALYZING {analyzingCount}...
					{/if}
				</span>
				<span>TOTAL: {formatBytes(totalBytes)}</span>
			</div>

			{#if files.length > 4}
				<div class="queue-filter">
					<span class="filter-icon" aria-hidden="true">
						<CyberIcon name="search" size={13} />
					</span>
					<input
						type="search"
						class="cyber-input filter-input"
						bind:value={searchQuery}
						placeholder={`Filter ${files.length} uploaded files by name or format...`}
						aria-label="Filter uploaded files"
					/>
				</div>
			{/if}

			<div class="bulk-bar">
				<label class="select-all-label mono">
					<input
						type="checkbox"
						class="cyber-checkbox"
						checked={allFilteredChecked}
						onchange={handleToggleSelectAll}
					/>
					<span>{allFilteredChecked ? 'DESELECT ALL' : 'SELECT ALL'}</span>
				</label>

				<div class="bulk-actions">
					{#if checkedList.length > 0}
						<span class="cyber-badge cyber-badge-cyan">
							{checkedList.length} SELECTED
						</span>
						<button
							type="button"
							id="delete-selected-files"
							class="cyber-btn cyber-btn-danger btn-compact"
							onclick={handleDeleteSelected}
						>
							<CyberIcon name="trash" size={13} />
							<span>DELETE SELECTED ({checkedList.length})</span>
						</button>
					{:else}
						<span class="bulk-hint mono">Click any record or checkbox (Shift+click range)</span>
					{/if}
				</div>
			</div>

			<ul class="file-list" aria-label="Uploaded files">
				{#each visibleFilteredFiles as item, idx (item.id)}
					{@const dataCapable = isAllowedCsvJsonFile(item.name)}
					{@const isSelected = selectedFileId === item.id}
					{@const isChecked = Boolean(checkedIds[item.id])}
					<li
						class="file-row"
						class:file-row-selected={isSelected}
						class:file-row-checked={isChecked}
					>
						<label
							class="file-main file-record-hit"
							onpointerdown={(e) => {
								pendingShiftKey = e.shiftKey;
							}}
						>
							<input
								type="checkbox"
								class="cyber-checkbox"
								checked={isChecked}
								aria-label={`Select ${item.name} for deletion`}
								onclick={(e) => handleToggleCheck(item.id, idx, e)}
							/>
							<span class="row-num mono">#{String(idx + 1).padStart(2, '0')}</span>
							<span class="ext-pill mono" class:ext-text={dataCapable}>
								{item.extension}
							</span>
							<div class="file-info">
								<div class="file-name mono" title={item.relativePath || item.name}>{item.name}</div>
								<div class="file-meta mono">
									<span>{formatBytes(item.size)}</span>
									<span>·</span>
									<span>
										{item.status === 'analyzing'
											? 'ANALYZING...'
											: item.status === 'queued'
												? 'QUEUED (LAZY PREVIEW)'
												: item.analysis.formatLabel}
									</span>
									{#if !item.analysis.isBinaryLikely && item.analysis.lineCount > 0}
										<span>·</span>
										<span>{item.analysis.lineCount}L</span>
									{/if}
									{#if item.analysis.inspected}
										<span>·</span>
										<span>{item.analysis.recordCount} rec</span>
									{/if}
									{#if item.sha256}
										<span>·</span>
										<span title={`SHA-256: ${item.sha256}`}>
											#{item.sha256.slice(0, 8)}
										</span>
									{/if}
								</div>
							</div>
						</label>

						<div class="file-actions">
							{#if onSelectFile}
								<button
									type="button"
									class="cyber-btn btn-compact"
									class:cyber-btn-primary={isSelected}
									onclick={() => onSelectFile(isSelected ? null : item.id)}
									title={isSelected ? 'Show all files preview & aggregate analysis' : 'Preview & inspect this file'}
								>
									<CyberIcon name="eye" size={13} />
									<span>{isSelected ? 'PREVIEWING' : 'PREVIEW / INSPECT'}</span>
								</button>
							{/if}
							{#if onLoadToEditor}
								<button
									type="button"
									class="cyber-btn btn-compact"
									disabled={loadingFileId === item.id}
									onclick={() => onLoadToEditor(item, 'replace')}
									title="Load file contents into the editor (replaces current editor content)"
								>
									<CyberIcon name="file-code" size={13} />
									<span>{loadingFileId === item.id ? 'READING...' : 'LOAD -> EDITOR'}</span>
								</button>
								<button
									type="button"
									class="cyber-btn cyber-btn-ghost btn-compact"
									disabled={loadingFileId === item.id}
									onclick={() => onLoadToEditor(item, 'append')}
									title="Append file contents to the end of the editor"
								>
									<span>+ APPEND</span>
								</button>
							{/if}
							<button
								type="button"
								class="cyber-btn cyber-btn-danger btn-icon"
								onclick={() => onRemoveFile(item.id)}
								aria-label={`Remove ${item.name}`}
								title={`Remove ${item.name}`}
							>
								<CyberIcon name="trash" size={13} />
							</button>
						</div>
					</li>
				{/each}
			</ul>

			{#if filteredFiles.length > listLimit}
				<div class="list-pag-bar mono">
					<span>Showing {visibleFilteredFiles.length} of {filteredFiles.length} rows</span>
					<div class="list-pag-btns">
						<button
							type="button"
							class="cyber-btn btn-compact"
							onclick={() => (listLimit += LIST_PAGE_SIZE)}
						>
							LOAD +{Math.min(LIST_PAGE_SIZE, filteredFiles.length - listLimit)} ROWS
						</button>
					</div>
				</div>
			{/if}
		{:else}
			<div class="empty-queue mono">
				<span class="prompt">&gt;_</span>
				<span>No files queued yet. Drop or select .csv or .json files to inspect &amp; upload to media/csv and media/json.</span>
			</div>
		{/if}
	</div>
</section>

<style>
	.file-bay {
		display: flex;
		flex-direction: column;
	}

	.header-meta {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}

	.file-bay-body {
		padding: 1rem;
		display: flex;
		flex-direction: column;
		gap: 0.85rem;
	}

	.sr-only {
		position: absolute;
		width: 1px;
		height: 1px;
		padding: 0;
		margin: -1px;
		overflow: hidden;
		clip: rect(0, 0, 0, 0);
		white-space: nowrap;
		border: 0;
	}

	.dropzone {
		position: relative;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		text-align: center;
		gap: 0.75rem;
		padding: 1.45rem 1rem;
		border-radius: var(--radius-md);
		border: 1px dashed var(--border-mid);
		background: var(--bg-dropzone);
		cursor: pointer;
		transition:
			border-color 160ms ease,
			background-color 160ms ease,
			box-shadow 160ms ease,
			transform 140ms ease;
	}

	.dropzone:hover,
	.dropzone-active {
		border-color: var(--cyber-cyan);
		border-style: solid;
		background: var(--bg-dropzone-active);
		box-shadow: var(--shadow-glow);
	}

	.dropzone-active {
		transform: scale(0.995);
	}

	.corner {
		position: absolute;
		width: 11px;
		height: 11px;
		border-color: var(--cyber-cyan);
		border-style: solid;
		opacity: 0.75;
		pointer-events: none;
	}

	.corner.tl {
		top: 6px;
		left: 6px;
		border-width: 2px 0 0 2px;
	}
	.corner.tr {
		top: 6px;
		right: 6px;
		border-width: 2px 2px 0 0;
	}
	.corner.bl {
		bottom: 6px;
		left: 6px;
		border-width: 0 0 2px 2px;
	}
	.corner.br {
		bottom: 6px;
		right: 6px;
		border-width: 0 2px 2px 0;
	}

	.drop-icon-wrap {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 48px;
		height: 48px;
		border-radius: 12px;
		color: var(--cyber-cyan);
		background: var(--badge-cyan-bg);
		border: 1px solid var(--badge-cyan-border);
		box-shadow: var(--shadow-glow);
	}

	.drop-copy {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
	}

	.drop-title {
		margin: 0;
		font-size: 0.88rem;
		font-weight: 600;
		letter-spacing: 0.04em;
		color: var(--text-primary);
	}

	.highlight {
		color: var(--cyber-cyan);
		text-decoration: underline;
		text-underline-offset: 3px;
	}

	.drop-subtitle {
		margin: 0;
		font-size: 0.69rem;
		color: var(--text-muted);
		letter-spacing: 0.04em;
	}

	.drop-cta {
		pointer-events: none;
	}

	.queue-header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		font-size: 0.7rem;
		letter-spacing: 0.06em;
		color: var(--text-secondary);
		padding: 0 0.15rem;
	}

	.queue-filter {
		position: relative;
		display: flex;
		align-items: center;
	}

	.filter-icon {
		position: absolute;
		left: 0.65rem;
		color: var(--text-muted);
		pointer-events: none;
		display: inline-flex;
	}

	.filter-input {
		padding-left: 2rem;
		font-size: 0.75rem;
	}

	.file-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.55rem;
		max-height: 430px;
		overflow-y: auto;
	}

	.row-num {
		font-size: 0.68rem;
		font-weight: 700;
		color: var(--text-muted);
		flex-shrink: 0;
	}

	.file-row {
		position: relative;
		display: flex;
		flex-direction: column;
		gap: 0.55rem;
		padding: 0.65rem 0.75rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
		transition: border-color 140ms ease, background-color 140ms ease;
	}

	.file-record-hit {
		cursor: pointer;
		user-select: none;
	}

	.file-record-hit::before {
		content: '';
		position: absolute;
		inset: 0;
		z-index: 0;
		border-radius: inherit;
	}

	.file-record-hit > * {
		position: relative;
		z-index: 1;
	}

	.bulk-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.5rem;
		padding: 0.45rem 0.65rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
	}

	.select-all-label {
		display: inline-flex;
		align-items: center;
		gap: 0.45rem;
		font-size: 0.7rem;
		font-weight: 700;
		color: var(--text-secondary);
		cursor: pointer;
		user-select: none;
	}

	.bulk-actions {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.45rem;
	}

	.bulk-hint {
		font-size: 0.66rem;
		color: var(--text-muted);
	}

	.cyber-checkbox {
		width: 15px;
		height: 15px;
		accent-color: var(--cyber-cyan);
		cursor: pointer;
		flex-shrink: 0;
	}

	.list-pag-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.5rem;
		padding: 0.48rem 0.65rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
		font-size: 0.7rem;
		color: var(--text-secondary);
	}

	.file-row:hover,
	.file-row-selected,
	.file-row-checked {
		border-color: var(--cyber-cyan);
		box-shadow: var(--shadow-glow);
	}

	.file-row-checked {
		background: var(--bg-hover);
	}

	.file-main {
		display: flex;
		align-items: center;
		gap: 0.65rem;
		min-width: 0;
	}

	.ext-pill {
		flex-shrink: 0;
		padding: 0.25rem 0.45rem;
		border-radius: 5px;
		font-size: 0.67rem;
		font-weight: 700;
		letter-spacing: 0.05em;
		background: var(--badge-bg);
		border: 1px solid var(--badge-border);
		color: var(--badge-text);
	}

	.ext-pill.ext-text {
		background: var(--badge-cyan-bg);
		border-color: var(--badge-cyan-border);
		color: var(--badge-cyan-text);
	}

	.file-info {
		min-width: 0;
		flex: 1;
	}

	.file-name {
		font-size: 0.79rem;
		font-weight: 600;
		color: var(--text-primary);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.file-meta {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		font-size: 0.67rem;
		color: var(--text-muted);
	}

	.file-actions {
		position: relative;
		z-index: 2;
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.4rem;
		pointer-events: none;
	}

	.file-actions :global(button) {
		pointer-events: auto;
	}

	.btn-compact {
		padding: 0.3rem 0.58rem;
		font-size: 0.69rem;
	}

	.btn-icon {
		margin-left: auto;
		padding: 0.3rem 0.45rem;
	}

	.empty-queue {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.65rem 0.75rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-subtle);
		background: var(--bg-subpanel);
		font-size: 0.73rem;
		color: var(--text-muted);
	}

	.prompt {
		color: var(--cyber-cyan);
		font-weight: 700;
	}

	@media (max-width: 640px) {
		.file-bay-body {
			padding: 0.85rem;
		}
		.dropzone {
			padding: 1.1rem 0.75rem;
		}
		.file-actions .btn-compact {
			flex: 1 1 auto;
		}
	}
</style>
