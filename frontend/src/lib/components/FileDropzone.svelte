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

	type QueueFilter = 'all' | 'csv' | 'json' | 'saved' | 'pending';

	let fileInputEl: HTMLInputElement | null = $state(null);
	let folderInputEl: HTMLInputElement | null = $state(null);
	let isDragging = $state(false);
	let dragDepth = $state(0);
	let searchQuery = $state('');
	let queueFilter: QueueFilter = $state('all');
	let listLimit = $state(LIST_PAGE_SIZE);
	let checkedIds = $state<Record<string, boolean>>({});
	let lastCheckedIndex = $state<number | null>(null);
	let pendingShiftKey = false;

	let totalBytes = $derived(files.reduce((sum, item) => sum + item.size, 0));
	let analyzingCount = $derived(files.filter((f) => f.status === 'analyzing').length);
	let savedCount = $derived(files.filter((f) => Boolean(f.uploadedToMedia)).length);
	let pendingCount = $derived(files.length - savedCount);
	let csvCount = $derived(files.filter((f) => f.extension === 'CSV').length);
	let jsonCount = $derived(files.filter((f) => f.extension === 'JSON').length);
	let filteredFiles = $derived.by(() => {
		const q = searchQuery.trim().toLowerCase();
		return files.filter((item) => {
			if (queueFilter === 'csv' && item.extension !== 'CSV') return false;
			if (queueFilter === 'json' && item.extension !== 'JSON') return false;
			if (queueFilter === 'saved' && !item.uploadedToMedia) return false;
			if (queueFilter === 'pending' && item.uploadedToMedia) return false;
			if (!q) return true;
			return (
				item.name.toLowerCase().includes(q) ||
				(item.relativePath ?? '').toLowerCase().includes(q) ||
				item.extension.toLowerCase().includes(q) ||
				item.analysis.formatLabel.toLowerCase().includes(q)
			);
		});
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

	function triggerFolderPicker(event: MouseEvent) {
		event.stopPropagation();
		folderInputEl?.click();
	}

	function handleClearSavedOnly() {
		const savedIds = files.filter((f) => f.uploadedToMedia).map((f) => f.id);
		if (savedIds.length === 0) return;
		if (onRemoveFiles) {
			onRemoveFiles(savedIds);
		} else {
			for (const id of savedIds) onRemoveFile(id);
		}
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
			<CyberIcon name="upload" size={16} />
			<span>CSV &amp; JSON File Uploader</span>
		</div>
		<div class="header-meta">
			<span class="cyber-badge cyber-badge-cyan">
				{files.length} {files.length === 1 ? 'File' : 'Files'}
			</span>
			{#if files.length > 0}
				<button
					type="button"
					class="cyber-btn cyber-btn-danger btn-compact"
					onclick={onClearFiles}
					title="Clear all attached files"
				>
					<CyberIcon name="trash" size={13} />
					<span>Clear</span>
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
		<input
			bind:this={folderInputEl}
			type="file"
			multiple
			class="sr-only"
			aria-label="Upload a folder of CSV or JSON files"
			{...({ webkitdirectory: '', directory: '' } as Record<string, string>)}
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
			<div class="drop-icon-wrap" aria-hidden="true">
				<CyberIcon name="upload" size={22} />
			</div>

			<div class="drop-copy">
				<p class="drop-title">
					{#if isDragging}
						Release to queue CSV &amp; JSON files
					{:else}
						Drop CSV or JSON datasets or folders here, or <span class="highlight">browse</span>
					{/if}
				</p>
				<div class="drop-pills">
					<span class="cyber-badge cyber-badge-csv">.CSV -&gt; media/&lt;ip&gt;/sesiN/csv/</span>
					<span class="cyber-badge cyber-badge-json">.JSON -&gt; media/&lt;ip&gt;/sesiN/json/</span>
				</div>
			</div>

			<div class="drop-cta-row">
				<span class="cyber-btn cyber-btn-primary">
					<CyberIcon name="plus" size={14} />
					<span>Select Files</span>
				</span>
				<button
					type="button"
					class="cyber-btn drop-folder-btn"
					onclick={triggerFolderPicker}
					title="Select an entire folder containing CSV or JSON files"
				>
					<CyberIcon name="folder" size={14} />
					<span>Select Folder</span>
				</button>
			</div>
		</div>

		{#if files.length > 0}
			<div class="queue-header mono">
				<span>
					QUEUE ({files.length})
					{#if savedCount > 0}
						· {savedCount} UPLOADED
					{/if}
					{#if analyzingCount > 0}
						· ANALYZING {analyzingCount}...
					{/if}
				</span>
				<div class="queue-right">
					{#if savedCount > 0}
						<button
							type="button"
							class="link-clear-saved mono"
							onclick={handleClearSavedOnly}
							title="Remove already-uploaded items from the local queue"
						>
							Clear uploaded ({savedCount})
						</button>
					{/if}
					<span>TOTAL: {formatBytes(totalBytes)}</span>
				</div>
			</div>

			<div class="queue-controls-row">
				<div class="q-filter-pills" role="group" aria-label="Filter queue by type or status">
					<button
						type="button"
						class="q-pill"
						class:active={queueFilter === 'all'}
						onclick={() => (queueFilter = 'all')}
					>
						All ({files.length})
					</button>
					{#if csvCount > 0}
						<button
							type="button"
							class="q-pill"
							class:active={queueFilter === 'csv'}
							onclick={() => (queueFilter = 'csv')}
						>
							CSV ({csvCount})
						</button>
					{/if}
					{#if jsonCount > 0}
						<button
							type="button"
							class="q-pill"
							class:active={queueFilter === 'json'}
							onclick={() => (queueFilter = 'json')}
						>
							JSON ({jsonCount})
						</button>
					{/if}
					{#if savedCount > 0}
						<button
							type="button"
							class="q-pill"
							class:active={queueFilter === 'pending'}
							onclick={() => (queueFilter = 'pending')}
						>
							Pending ({pendingCount})
						</button>
						<button
							type="button"
							class="q-pill"
							class:active={queueFilter === 'saved'}
							onclick={() => (queueFilter = 'saved')}
						>
							Saved ({savedCount})
						</button>
					{/if}
				</div>

				{#if files.length > 3}
					<div class="queue-filter">
						<span class="filter-icon" aria-hidden="true">
							<CyberIcon name="search" size={13} />
						</span>
						<input
							type="search"
							class="cyber-input filter-input"
							bind:value={searchQuery}
							placeholder={`Filter ${files.length} files...`}
							aria-label="Filter uploaded files"
						/>
					</div>
				{/if}
			</div>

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
							<span
								class="ext-pill mono"
								class:ext-csv={item.extension === 'CSV'}
								class:ext-json={item.extension === 'JSON' || !dataCapable}
							>
								{item.extension}
							</span>
							{#if item.uploadedToMedia}
								<span
									class="saved-pill mono"
									title={item.storedRelativePath ? `Uploaded to media/${item.storedRelativePath}` : 'Uploaded to media/'}
								>
									SAVED
								</span>
							{/if}
							<div class="file-info">
								<div class="file-name mono" title={item.relativePath || item.name}>{item.name}</div>
								<div class="file-meta mono">
									<span>{formatBytes(item.size)}</span>
									<span>·</span>
									<span class:meta-err={item.analysis.inspected && !item.analysis.valid}>
										{item.status === 'analyzing'
											? 'Analyzing...'
											: item.status === 'queued'
												? 'Queued'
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
									<span>{isSelected ? 'Focused' : 'Inspect'}</span>
								</button>
							{/if}
							{#if onLoadToEditor}
								<button
									type="button"
									class="cyber-btn btn-compact"
									disabled={loadingFileId === item.id}
									onclick={() => onLoadToEditor(item, 'replace')}
									title="Load file contents into Text Editor (replaces current editor content)"
								>
									<CyberIcon name="file-code" size={13} />
									<span>{loadingFileId === item.id ? 'Reading...' : 'Edit'}</span>
								</button>
								<button
									type="button"
									class="cyber-btn cyber-btn-ghost btn-compact"
									disabled={loadingFileId === item.id}
									onclick={() => onLoadToEditor(item, 'append')}
									title="Append file contents to the end of Text Editor"
								>
									<span>+ Append</span>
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
			<div class="empty-queue">
				<CyberIcon name="folder" size={15} />
				<span>Queue is empty. Drop or select <strong>.csv</strong> / <strong>.json</strong> datasets above to preview and upload into <code>media/</code>.</span>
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
		gap: 0.72rem;
		padding: 1.35rem 1rem;
		border-radius: var(--radius-md);
		border: 1.5px dashed var(--border-mid);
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
		border-color: var(--cyber-sky);
		border-style: solid;
		background: var(--bg-dropzone-active);
		box-shadow: var(--shadow-glow);
	}

	.dropzone-active {
		transform: scale(0.996);
	}

	.drop-icon-wrap {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 44px;
		height: 44px;
		border-radius: 12px;
		color: #ffffff;
		background: linear-gradient(135deg, #0284c7, #2563eb);
		box-shadow: 0 4px 14px rgba(37, 99, 235, 0.25);
	}

	.drop-copy {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 0.45rem;
	}

	.drop-title {
		margin: 0;
		font-size: 0.92rem;
		font-weight: 600;
		color: var(--text-heading);
	}

	.highlight {
		color: var(--cyber-sky);
		text-decoration: underline;
		text-underline-offset: 3px;
	}

	.drop-pills {
		display: flex;
		align-items: center;
		justify-content: center;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.drop-cta-row {
		display: flex;
		align-items: center;
		justify-content: center;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.drop-cta-row > span {
		pointer-events: none;
	}

	.drop-folder-btn {
		position: relative;
		z-index: 2;
	}

	.queue-header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.4rem;
		font-size: 0.7rem;
		letter-spacing: 0.06em;
		color: var(--text-secondary);
		padding: 0 0.15rem;
	}

	.queue-right {
		display: flex;
		align-items: center;
		gap: 0.65rem;
	}

	.link-clear-saved {
		background: transparent;
		border: none;
		padding: 0;
		color: var(--cyber-sky);
		font-size: 0.69rem;
		font-weight: 600;
		text-decoration: underline;
		cursor: pointer;
	}

	.queue-controls-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.q-filter-pills {
		display: inline-flex;
		flex-wrap: wrap;
		gap: 0.28rem;
	}

	.q-pill {
		padding: 0.22rem 0.54rem;
		border-radius: 999px;
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
		color: var(--text-secondary);
		font-size: 0.69rem;
		font-weight: 600;
		cursor: pointer;
	}

	.q-pill:hover {
		border-color: var(--cyber-sky);
		color: var(--text-heading);
	}

	.q-pill.active {
		color: #ffffff;
		border-color: transparent;
		background: linear-gradient(135deg, #0284c7, #2563eb);
	}

	.queue-filter {
		position: relative;
		display: flex;
		align-items: center;
		flex: 1 1 190px;
		max-width: 300px;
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
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.55rem 0.75rem;
		padding: 0.55rem 0.75rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-dim);
		background: var(--bg-panel);
		transition: border-color 140ms ease, background-color 140ms ease;
	}

	.file-main {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		min-width: 0;
		flex: 1 1 280px;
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

	.ext-pill {
		flex-shrink: 0;
		padding: 0.22rem 0.48rem;
		border-radius: 6px;
		font-size: 0.67rem;
		font-weight: 700;
		letter-spacing: 0.04em;
		background: var(--badge-bg);
		border: 1px solid var(--badge-border);
		color: var(--badge-text);
	}

	.ext-pill.ext-csv {
		background: var(--csv-bg);
		border-color: var(--csv-border);
		color: var(--csv-accent);
	}

	.ext-pill.ext-json {
		background: var(--json-bg);
		border-color: var(--json-border);
		color: var(--json-accent);
	}

	.saved-pill {
		flex-shrink: 0;
		padding: 0.16rem 0.42rem;
		border-radius: 5px;
		font-size: 0.62rem;
		font-weight: 700;
		background: var(--csv-bg);
		border: 1px solid var(--csv-border);
		color: var(--csv-accent);
	}

	.meta-err {
		color: var(--status-danger);
		font-weight: 600;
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
		gap: 0.55rem;
		padding: 0.72rem 0.85rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-subtle);
		background: var(--bg-subpanel);
		font-size: 0.8rem;
		color: var(--text-secondary);
	}

	.empty-queue code {
		font-family: var(--font-mono);
		font-size: 0.76rem;
		color: var(--cyber-sky);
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
