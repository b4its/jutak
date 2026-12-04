<script lang="ts">
	import { getContext, tick } from 'svelte';
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import type { ToastLevel } from '#lib/components/CyberToastStack.svelte';
	import {
		EDITOR_PRESETS,
		FORMAT_OPTIONS,
		SOURCE_PLACEHOLDER,
		analyzeCsvJsonContent,
		buildPreviewSrcDoc,
		detectContentFormat,
		formatBytes,
		formatContentByKind,
		getSnippetsForFormat,
		type EditorMode,
		type FormatSelector
	} from '#lib/utils/attackHelpers.ts';

	interface Props {
		value?: string;
		activeFilename?: string | null;
		theme?: 'dark' | 'light';
		formatSelector?: FormatSelector;
		onLog?: (category: string, message: string) => void;
	}

	let {
		value = $bindable(''),
		activeFilename = null,
		theme = 'dark',
		formatSelector = $bindable<FormatSelector>('auto'),
		onLog
	}: Props = $props();

	let mode: EditorMode = $state('split');
	let sourceEl: HTMLTextAreaElement | null = $state(null);
	let gutterEl: HTMLDivElement | null = $state(null);

	let cursorLine = $state(1);
	let cursorCol = $state(1);
	let copied = $state(false);
	let previewDark = $state(true);
	let selectedPresetId = $state('');
	let lastSyncedTheme: 'dark' | 'light' | null = null;

	$effect(() => {
		if (theme !== lastSyncedTheme) {
			lastSyncedTheme = theme;
			previewDark = theme === 'dark';
		}
	});

	let formatInfo = $derived(detectContentFormat(value, formatSelector));
	let dataStats = $derived(analyzeCsvJsonContent(value, formatSelector));
	let previewSrcDoc = $derived(buildPreviewSrcDoc(value, previewDark, formatSelector));
	let activeSnippets = $derived(getSnippetsForFormat(formatInfo.kind));

	let lineCount = $derived(value === '' ? 1 : value.split('\n').length);
	let charCount = $derived(value.length);
	let byteCount = $derived(new TextEncoder().encode(value).length);
	let wordCount = $derived(value.trim() ? value.trim().split(/\s+/).length : 0);

	let lineNumbers = $derived(Array.from({ length: lineCount }, (_, idx) => idx + 1));

	const toastCtx = getContext<{
		push: (input: { level?: ToastLevel; title: string; message: string; durationMs?: number }) => void;
	} | undefined>('jutak-toast');

	function emitLog(category: string, msg: string) {
		onLog?.(category, msg);
	}

	function notify(level: ToastLevel, title: string, message: string) {
		toastCtx?.push({ level, title, message });
	}

	async function switchMode(nextMode: EditorMode) {
		if (nextMode === mode) return;
		mode = nextMode;
		await tick();
		sourceEl?.focus();
		updateCursorStats();
		emitLog('EDITOR', `Switched editor view to ${nextMode.toUpperCase()} mode`);
	}

	function syncGutterScroll() {
		if (sourceEl && gutterEl) {
			gutterEl.scrollTop = sourceEl.scrollTop;
		}
	}

	function updateCursorStats() {
		if (!sourceEl) return;
		const pos = sourceEl.selectionStart ?? 0;
		const textBefore = value.slice(0, pos);
		const lines = textBefore.split('\n');
		cursorLine = lines.length;
		cursorCol = (lines[lines.length - 1]?.length ?? 0) + 1;
	}

	async function handleSourceKeyDown(event: KeyboardEvent) {
		if (!sourceEl) return;

		if (event.key === 'Tab') {
			event.preventDefault();
			const start = sourceEl.selectionStart;
			const end = sourceEl.selectionEnd;

			if (event.shiftKey) {
				// Outdent current line or selection
				const lineStart = value.lastIndexOf('\n', start - 1) + 1;
				const selectedBlock = value.slice(lineStart, end);
				const outdented = selectedBlock.replace(/^ {1,2}/gm, '');
				const removed = selectedBlock.length - outdented.length;
				value = value.slice(0, lineStart) + outdented + value.slice(end);
				await tick();
				sourceEl.selectionStart = Math.max(lineStart, start - (removed > 0 ? 2 : 0));
				sourceEl.selectionEnd = Math.max(lineStart, end - removed);
			} else if (start !== end) {
				const lineStart = value.lastIndexOf('\n', start - 1) + 1;
				const selectedBlock = value.slice(lineStart, end);
				const indented = selectedBlock.replace(/^/gm, '  ');
				const added = indented.length - selectedBlock.length;
				value = value.slice(0, lineStart) + indented + value.slice(end);
				await tick();
				sourceEl.selectionStart = start + 2;
				sourceEl.selectionEnd = end + added;
			} else {
				value = value.slice(0, start) + '  ' + value.slice(end);
				await tick();
				sourceEl.selectionStart = sourceEl.selectionEnd = start + 2;
			}
			updateCursorStats();
		}
	}

	async function insertSnippet(openTag: string, closeTag = '', placeholder = '') {
		if (!sourceEl) {
			value += `${openTag}${placeholder}${closeTag}`;
			return;
		}
		const start = sourceEl.selectionStart ?? value.length;
		const end = sourceEl.selectionEnd ?? value.length;
		const selected = value.slice(start, end);
		const inner = selected || placeholder;
		const inserted = `${openTag}${inner}${closeTag}`;

		value = value.slice(0, start) + inserted + value.slice(end);
		await tick();
		sourceEl.focus();
		const caretStart = start + openTag.length;
		const caretEnd = caretStart + inner.length;
		sourceEl.setSelectionRange(caretStart, caretEnd);
		updateCursorStats();
	}

	function handleApplyPreset() {
		const preset = EDITOR_PRESETS.find((item) => item.id === selectedPresetId);
		if (!preset) return;
		value = preset.content;
		formatSelector = preset.format;
		const msg = `Loaded "${preset.label}" (${formatBytes(preset.content.length)})`;
		emitLog('TEMPLATE', msg);
		notify('info', 'TEMPLATE LOADED', msg);
		selectedPresetId = '';
	}

	function handleBeautify() {
		if (!value.trim()) return;
		const { formatted, note } = formatContentByKind(value, formatInfo.kind);
		value = formatted;
		emitLog('FORMAT', note);
		notify(note.toLowerCase().includes('error') ? 'warning' : 'info', 'FORMAT BUFFER', note);
	}

	async function handleCopy() {
		if (!value) return;
		try {
			await navigator.clipboard.writeText(value);
			copied = true;
			const msg = `Copied ${formatBytes(byteCount)} to clipboard`;
			emitLog('CLIPBOARD', msg);
			notify('success', 'COPIED TO CLIPBOARD', msg);
			setTimeout(() => {
				copied = false;
			}, 1800);
		} catch {
			const msg = 'Clipboard access blocked by browser permissions';
			emitLog('ERROR', msg);
			notify('error', 'CLIPBOARD BLOCKED', msg);
		}
	}

	function handleDownload() {
		const ext = formatInfo.ext || 'txt';
		const downloadName = activeFilename ? `edited-${activeFilename}` : `jutak-payload.${ext}`;
		const blob = new Blob([value], { type: formatInfo.mime || 'text/plain;charset=utf-8' });
		const url = URL.createObjectURL(blob);
		const anchor = document.createElement('a');
		anchor.href = url;
		anchor.download = downloadName;
		anchor.click();
		URL.revokeObjectURL(url);
		const msg = `Downloaded "${downloadName}" (${formatBytes(byteCount)})`;
		emitLog('EXPORT', msg);
		notify('success', 'FILE EXPORTED', msg);
	}

	function handleClear() {
		value = '';
		cursorLine = 1;
		cursorCol = 1;
		emitLog('EDITOR', 'Cleared editor buffer');
		notify('warning', 'BUFFER CLEARED', 'Cleared all content from Text Editor.');
	}
</script>

<section class="cyber-panel editor-shell" aria-labelledby="editor-heading">
	<header class="cyber-panel-header editor-header">
		<div class="header-left">
			<div class="terminal-label" id="editor-heading">
				<CyberIcon name="code" size={15} />
				<span>02 // CSV_&_JSON_DATA_EDITOR</span>
			</div>
			{#if activeFilename}
				<span class="cyber-badge" title={`Editing loaded file: ${activeFilename}`}>
					SRC: {activeFilename}
				</span>
			{/if}
			<span class="cyber-badge cyber-badge-cyan">
				{formatInfo.label}
			</span>
		</div>

		<div class="mode-tabs" role="tablist" aria-label="Editor display mode">
			<button
				type="button"
				role="tab"
				aria-selected={mode === 'source'}
				class="mode-tab"
				class:active={mode === 'source'}
				onclick={() => switchMode('source')}
			>
				<CyberIcon name="code" size={14} />
				<span>SOURCE</span>
			</button>
			<button
				type="button"
				role="tab"
				aria-selected={mode === 'split'}
				class="mode-tab"
				class:active={mode === 'split'}
				onclick={() => switchMode('split')}
			>
				<CyberIcon name="split" size={14} />
				<span>SPLIT PREVIEW</span>
			</button>
		</div>
	</header>

	<!-- CSV & JSON Toolbar -->
	<div class="toolbar">
		<div class="toolbar-group" aria-label="Quick format snippets">
			<span class="tool-caption mono">SNIPPETS:</span>
			{#each activeSnippets as snip (snip.label)}
				<button
					type="button"
					class="tool-btn"
					onclick={() => insertSnippet(snip.openTag, snip.closeTag, snip.placeholder)}
					title={snip.title}
				>
					{snip.label}
				</button>
			{/each}
		</div>

		<div class="toolbar-actions">
			<select
				class="preset-select mono"
				aria-label="Select editor format mode"
				bind:value={formatSelector}
				onchange={() => emitLog('FORMAT', `Format mode set to ${formatSelector.toUpperCase()}`)}
			>
				{#each FORMAT_OPTIONS as opt (opt.value)}
					<option value={opt.value}>{opt.label}</option>
				{/each}
			</select>

			<select
				class="preset-select mono"
				aria-label="Insert template preset"
				bind:value={selectedPresetId}
				onchange={handleApplyPreset}
			>
				<option value="">+ FORMAT PRESET...</option>
				{#each EDITOR_PRESETS as preset (preset.id)}
					<option value={preset.id}>{preset.label}</option>
				{/each}
			</select>

			<button type="button" class="cyber-btn btn-xs" onclick={handleBeautify} disabled={!value.trim()} title="Format / normalize active CSV or JSON buffer">
				FORMAT
			</button>
		</div>
	</div>

	<!-- Main Editor Surface -->
	<div class="editor-stage" class:split-layout={mode === 'split'}>
		<div class="source-pane">
			<div class="pane-subheader mono">
				<span class="pane-title-truncate">RAW DATA BUFFER · ONLY CSV &amp; JSON ALLOWED</span>
				<span class="cursor-pos">LN {cursorLine}, COL {cursorCol}</span>
			</div>
			<div class="code-frame">
				<div bind:this={gutterEl} class="line-gutter mono" aria-hidden="true">
					{#each lineNumbers as ln (ln)}
						<div class="line-num">{ln}</div>
					{/each}
				</div>
				<textarea
					bind:this={sourceEl}
					bind:value
					class="code-textarea mono"
					spellcheck="false"
					autocapitalize="off"
					autocomplete="off"
					aria-label="CSV and JSON text editor"
					placeholder={SOURCE_PLACEHOLDER}
					onscroll={syncGutterScroll}
					onkeydown={handleSourceKeyDown}
					onkeyup={updateCursorStats}
					onclick={updateCursorStats}
					oninput={updateCursorStats}
				></textarea>
			</div>
		</div>

		{#if mode === 'split'}
			<div class="preview-pane">
				<div class="pane-subheader mono">
					<span class="preview-title">
						<CyberIcon name="eye" size={13} />
						<span>LIVE {formatInfo.kind.toUpperCase()} RENDER</span>
					</span>
					<div class="preview-controls">
						<button
							type="button"
							class="mini-toggle mono"
							class:toggle-on={previewDark}
							onclick={() => (previewDark = !previewDark)}
							title="Toggle preview canvas background"
						>
							BG: {previewDark ? 'DARK' : 'LIGHT'}
						</button>
					</div>
				</div>
				<iframe
					title="Sandboxed CSV and JSON Live Preview"
					class="preview-frame"
					sandbox=""
					srcdoc={previewSrcDoc}
				></iframe>
			</div>
		{/if}
	</div>

	<!-- Bottom Metrics & Utility Footer -->
	<footer class="editor-footer">
		<div class="metrics mono">
			<span>LINES: <strong>{lineCount}</strong></span>
			<span>WORDS: <strong>{wordCount}</strong></span>
			<span>CHARS: <strong>{charCount}</strong></span>
			<span>BYTES: <strong>{formatBytes(byteCount)}</strong></span>
			<span class="tag-summary" class:tag-error={!dataStats.valid && Boolean(value.trim())}>
				{dataStats.formatLabel}: <strong>{dataStats.recordCount} REC · {dataStats.fieldCount} FIELDS</strong>
			</span>
		</div>

		<div class="footer-actions">
			<button type="button" class="cyber-btn btn-xs" onclick={handleCopy} disabled={!value}>
				<CyberIcon name={copied ? 'check' : 'copy'} size={13} />
				<span>{copied ? 'COPIED!' : 'COPY RAW'}</span>
			</button>
			<button type="button" class="cyber-btn btn-xs" onclick={handleDownload} disabled={!value}>
				<CyberIcon name="download" size={13} />
				<span>EXPORT</span>
			</button>
			<button type="button" class="cyber-btn cyber-btn-danger btn-xs" onclick={handleClear} disabled={!value}>
				<CyberIcon name="trash" size={13} />
				<span>CLEAR</span>
			</button>
		</div>
	</footer>
</section>

<style>
	.editor-shell {
		display: flex;
		flex-direction: column;
		min-height: 580px;
	}

	.editor-header {
		flex-wrap: wrap;
	}

	.header-left {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.55rem;
	}

	.mode-tabs {
		display: inline-flex;
		padding: 3px;
		border-radius: var(--radius-sm);
		background: var(--bg-input);
		border: 1px solid var(--border-dim);
		gap: 3px;
	}

	.mode-tab {
		display: inline-flex;
		align-items: center;
		gap: 0.38rem;
		padding: 0.34rem 0.68rem;
		font-family: var(--font-mono);
		font-size: 0.72rem;
		font-weight: 600;
		letter-spacing: 0.04em;
		color: var(--text-muted);
		background: transparent;
		border: 1px solid transparent;
		border-radius: 4px;
		cursor: pointer;
		transition: all 140ms ease;
	}

	.mode-tab:hover {
		color: var(--text-primary);
		background: var(--bg-hover);
	}

	.mode-tab.active {
		color: #ffffff;
		background: linear-gradient(135deg, #0284c7, #2563eb);
		border-color: rgba(56, 189, 248, 0.75);
		box-shadow: 0 2px 12px rgba(37, 99, 235, 0.28);
	}

	.toolbar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.55rem;
		padding: 0.55rem 0.9rem;
		background: var(--bg-toolbar);
		border-bottom: 1px solid var(--border-dim);
	}

	.toolbar-group,
	.toolbar-actions {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.32rem;
	}

	.tool-caption {
		font-size: 0.68rem;
		color: var(--text-muted);
		margin-right: 0.2rem;
	}

	.tool-btn {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		height: 28px;
		min-width: 28px;
		padding: 0 0.48rem;
		border-radius: 5px;
		border: 1px solid var(--border-dim);
		background: var(--btn-bg);
		color: var(--text-secondary);
		font-family: var(--font-mono);
		font-size: 0.71rem;
		font-weight: 600;
		cursor: pointer;
		transition: all 120ms ease;
	}

	.tool-btn:hover {
		border-color: var(--cyber-cyan);
		color: var(--text-heading);
		background: var(--btn-hover-bg);
		box-shadow: var(--shadow-glow);
	}

	.preset-select:focus {
		border-color: var(--cyber-cyan);
		outline: none;
	}

	.btn-xs {
		padding: 0.28rem 0.56rem;
		font-size: 0.69rem;
	}

	.editor-stage {
		flex: 1;
		display: grid;
		grid-template-columns: 1fr;
		min-height: 410px;
	}

	.editor-stage.split-layout {
		grid-template-columns: minmax(0, 1.08fr) minmax(0, 0.92fr);
	}

	.source-pane,
	.preview-pane {
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 410px;
	}

	.split-layout .source-pane {
		border-right: 1px solid var(--border-dim);
	}

	.pane-subheader {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
		min-height: 34px;
		padding: 0.38rem 0.85rem;
		font-size: 0.67rem;
		letter-spacing: 0.05em;
		color: var(--text-muted);
		background: var(--bg-subheader);
		border-bottom: 1px solid var(--border-subtle);
	}

	.pane-title-truncate {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		min-width: 0;
	}

	.cursor-pos {
		white-space: nowrap;
		flex-shrink: 0;
		color: var(--cyber-sky);
	}

	.preview-title {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		color: var(--cyber-sky);
		white-space: nowrap;
	}

	.preview-controls {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.mini-toggle {
		padding: 0.16rem 0.46rem;
		border-radius: 4px;
		border: 1px solid var(--border-dim);
		background: var(--btn-bg);
		color: var(--text-secondary);
		font-size: 0.64rem;
		cursor: pointer;
		white-space: nowrap;
	}

	.mini-toggle.toggle-on {
		border-color: var(--cyber-cyan);
		color: var(--cyber-cyan);
	}

	.code-frame {
		position: relative;
		flex: 1;
		display: flex;
		min-height: 440px;
		max-height: 560px;
		background: var(--bg-input);
	}

	.line-gutter {
		width: 48px;
		flex-shrink: 0;
		padding: 0.85rem 0.45rem;
		overflow: hidden;
		user-select: none;
		text-align: right;
		font-size: 0.8rem;
		line-height: 1.6;
		color: var(--text-muted);
		background: var(--bg-gutter);
		border-right: 1px solid var(--border-subtle);
	}

	.line-num {
		height: 1.6em;
	}

	.code-textarea {
		flex: 1;
		width: 100%;
		min-height: 440px;
		resize: none;
		border: none;
		outline: none;
		padding: 0.85rem 0.95rem;
		background: transparent;
		color: var(--text-primary);
		font-size: 0.82rem;
		line-height: 1.6;
		tab-size: 2;
		white-space: pre;
		overflow: auto;
	}

	.code-textarea::placeholder {
		color: var(--text-muted);
		white-space: pre-wrap;
	}

	.preview-frame {
		flex: 1;
		width: 100%;
		min-height: 440px;
		border: none;
		background: var(--bg-input);
	}

	.editor-footer {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.65rem;
		padding: 0.62rem 1rem;
		background: var(--bg-subheader);
		border-top: 1px solid var(--border-dim);
		border-bottom-left-radius: var(--radius-lg);
		border-bottom-right-radius: var(--radius-lg);
	}

	.metrics {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.55rem 0.85rem;
		font-size: 0.7rem;
		color: var(--text-muted);
	}

	.metrics strong {
		color: var(--cyber-sky);
	}

	.tag-summary {
		color: var(--cyber-cyan);
	}

	.tag-summary.tag-error {
		color: #f43f5e;
	}

	.footer-actions {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.45rem;
	}

	@media (max-width: 960px) {
		.editor-shell {
			min-height: 0;
		}
		.editor-stage.split-layout {
			grid-template-columns: 1fr;
		}
		.split-layout .source-pane {
			border-right: none;
			border-bottom: 1px solid var(--border-dim);
		}
		.source-pane,
		.preview-pane,
		.editor-stage {
			min-height: 320px;
		}
		.code-frame,
		.code-textarea,
		.preview-frame {
			min-height: 320px;
		}
	}

	@media (max-width: 640px) {
		.mode-tabs {
			width: 100%;
			display: grid;
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		.mode-tab {
			justify-content: center;
			padding: 0.36rem 0.3rem;
			font-size: 0.65rem;
		}
		.toolbar {
			padding: 0.55rem 0.75rem;
		}
		.toolbar-actions {
			width: 100%;
		}
		.preset-select {
			flex: 1 1 150px;
			min-width: 0;
		}
		.pane-subheader {
			padding: 0.38rem 0.65rem;
			flex-wrap: wrap;
		}
		.line-gutter {
			width: 38px;
			padding: 0.75rem 0.35rem;
		}
		.code-textarea {
			padding: 0.75rem;
			font-size: 0.78rem;
		}
		.footer-actions {
			width: 100%;
		}
		.footer-actions .cyber-btn {
			flex: 1 1 auto;
		}
	}
</style>
