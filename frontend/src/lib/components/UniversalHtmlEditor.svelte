<script lang="ts">
	import { getContext, tick, untrack } from 'svelte';
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import type { ToastLevel } from '#lib/components/CyberToastStack.svelte';
	import {
		EDITOR_PRESETS,
		FORMAT_OPTIONS,
		SOURCE_PLACEHOLDER,
		analyzeCsvJsonContent,
		buildPreviewSrcDoc,
		convertContentBetweenFormats,
		detectContentFormat,
		formatBytes,
		formatContentByKind,
		generateHashedFilename,
		getSnippetsForFormat,
		minifyContentByKind,
		type EditorMode,
		type FormatSelector
	} from '#lib/utils/attackHelpers.ts';

	interface Props {
		value?: string;
		activeFilename?: string | null;
		theme?: 'dark' | 'light';
		formatSelector?: FormatSelector;
		onLog?: (category: string, message: string) => void;
		onSubmitToMedia?: () => void;
	}

	let {
		value = $bindable(''),
		activeFilename = null,
		theme = 'dark',
		formatSelector = $bindable<FormatSelector>('auto'),
		onLog,
		onSubmitToMedia
	}: Props = $props();

	let mode: EditorMode = $state('split');
	let sourceEl: HTMLTextAreaElement | null = $state(null);
	let gutterEl: HTMLDivElement | null = $state(null);

	let cursorLine = $state(1);
	let cursorCol = $state(1);
	let copied = $state(false);
	let canvasOverride: boolean | null = $state(null);
	let lastThemeProp: 'dark' | 'light' = untrack(() => theme);
	let previewDark = $derived(canvasOverride ?? theme === 'dark');

	$effect(() => {
		if (theme !== lastThemeProp) {
			lastThemeProp = theme;
			canvasOverride = null;
		}
	});

	let formatInfo = $derived(detectContentFormat(value, formatSelector));
	let dataStats = $derived(analyzeCsvJsonContent(value, formatSelector));
	let previewSrcDoc = $derived(buildPreviewSrcDoc(value, previewDark, formatSelector));
	let activeSnippets = $derived(getSnippetsForFormat(formatInfo.kind));

	const MAX_GUTTER_LINES = 3000;
	let lineCount = $derived(value === '' ? 1 : value.split('\n').length);
	let byteCount = $derived(new TextEncoder().encode(value).length);
	let wordCount = $derived(value.trim() ? value.trim().split(/\s+/).length : 0);

	let renderedGutterCount = $derived(Math.min(lineCount, MAX_GUTTER_LINES));
	let lineNumbers = $derived(Array.from({ length: renderedGutterCount }, (_, idx) => idx + 1));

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

		if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') {
			event.preventDefault();
			onSubmitToMedia?.();
			return;
		}
		if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's') {
			event.preventDefault();
			if (value.trim()) await handleDownload();
			return;
		}
		if ((event.ctrlKey || event.metaKey) && event.shiftKey && event.key.toLowerCase() === 'f') {
			event.preventDefault();
			handleBeautify();
			return;
		}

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

	function applyPreset(presetId: string) {
		const preset = EDITOR_PRESETS.find((item) => item.id === presetId);
		if (!preset) return;
		value = preset.content;
		formatSelector = preset.format;
		const msg = `Loaded "${preset.label}" (${formatBytes(preset.content.length)})`;
		emitLog('TEMPLATE', msg);
		notify('info', 'TEMPLATE LOADED', msg);
	}

	function selectFormatMode(next: FormatSelector) {
		formatSelector = next;
		emitLog('FORMAT', `Format mode set to ${next.toUpperCase()}`);
	}

	function handleBeautify() {
		if (!value.trim()) return;
		const { formatted, note } = formatContentByKind(value, formatInfo.kind);
		value = formatted;
		emitLog('FORMAT', note);
		notify(note.toLowerCase().includes('error') ? 'warning' : 'info', 'FORMAT BUFFER', note);
	}

	function handleMinify() {
		if (!value.trim()) return;
		const { formatted, note } = minifyContentByKind(value, formatInfo.kind);
		value = formatted;
		emitLog('FORMAT', note);
		notify(note.toLowerCase().includes('error') ? 'warning' : 'info', 'COMPACT BUFFER', note);
	}

	function handleConvertFormat() {
		if (!value.trim()) return;
		const res = convertContentBetweenFormats(value, formatInfo.kind);
		if (!res.ok) {
			notify('warning', 'CONVERSION SKIPPED', res.note);
			emitLog('WARN', res.note);
			return;
		}
		value = res.converted;
		formatSelector = res.targetKind;
		emitLog('FORMAT', res.note);
		notify('success', `CONVERTED TO ${res.targetKind.toUpperCase()}`, res.note);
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

	async function handleDownload() {
		const ext = formatInfo.ext === 'csv' ? 'csv' : 'json';
		const downloadName = await generateHashedFilename(ext);
		const blob = new Blob([value], { type: formatInfo.mime || 'text/plain;charset=utf-8' });
		const url = URL.createObjectURL(blob);
		const anchor = document.createElement('a');
		anchor.href = url;
		anchor.download = downloadName;
		anchor.click();
		setTimeout(() => URL.revokeObjectURL(url), 1000);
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
				<CyberIcon name="code" size={16} />
				<span>CSV &amp; JSON Studio Editor</span>
			</div>
			{#if activeFilename}
				<span class="cyber-badge" title={`Editing loaded file: ${activeFilename}`}>
					{activeFilename}
				</span>
			{/if}
			<span
				class="cyber-badge"
				class:cyber-badge-csv={formatInfo.kind === 'csv'}
				class:cyber-badge-json={formatInfo.kind === 'json'}
			>
				{formatInfo.label}
			</span>
		</div>

		<div class="header-right-controls">
			<div class="seg-group" role="group" aria-label="Editor format mode">
				{#each FORMAT_OPTIONS as opt (opt.value)}
					<button
						type="button"
						class="seg-btn"
						class:active={formatSelector === opt.value}
						aria-pressed={formatSelector === opt.value}
						onclick={() => selectFormatMode(opt.value)}
						data-format-option={opt.value}
					>
						{opt.value === 'auto' ? 'Auto' : opt.value.toUpperCase()}
					</button>
				{/each}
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
					<span>Code</span>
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
					<span>Split</span>
				</button>
			</div>
		</div>
	</header>

	<!-- Streamlined Toolbar: Snippets + Quick Templates + Format -->
	<div class="toolbar">
		<div class="toolbar-group" aria-label="Quick format snippets">
			<span class="tool-caption">Insert</span>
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
			<div class="preset-pills" role="group" aria-label="Quick templates">
				<span class="tool-caption">Templates</span>
				{#each EDITOR_PRESETS as preset (preset.id)}
					<button
						type="button"
						class="tool-btn preset-pill-btn"
						onclick={() => applyPreset(preset.id)}
						title={preset.description}
						data-preset-id={preset.id}
					>
						{preset.id === 'json-payload'
							? 'JSON Object'
							: preset.id === 'json-records'
								? 'JSON Array'
								: 'CSV Table'}
					</button>
				{/each}
			</div>

			<button type="button" class="cyber-btn btn-xs" onclick={handleBeautify} disabled={!value.trim()} title="Format / beautify buffer (Ctrl+Shift+F)">
				Format
			</button>
			<button type="button" class="cyber-btn cyber-btn-ghost btn-xs" onclick={handleMinify} disabled={!value.trim()} title="Minify JSON or compact CSV">
				<CyberIcon name="minimize" size={12} />
				<span>Minify</span>
			</button>
			<button
				type="button"
				class="cyber-btn cyber-btn-ghost btn-xs"
				onclick={handleConvertFormat}
				disabled={!value.trim() || !dataStats.valid}
				title={formatInfo.kind === 'json' ? 'Convert JSON records to CSV table' : 'Convert CSV rows to JSON array'}
			>
				<CyberIcon name="swap" size={12} />
				<span>To {formatInfo.kind === 'json' ? 'CSV' : 'JSON'}</span>
			</button>
		</div>
	</div>

	<!-- Main Editor Surface -->
	<div class="editor-stage" class:split-layout={mode === 'split'}>
		<div class="source-pane">
			<div class="pane-subheader">
				<span class="pane-title-truncate">Source Buffer ({formatInfo.ext.toUpperCase()})</span>
				<span class="cursor-pos mono">Ln {cursorLine}, Col {cursorCol}</span>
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
				<div class="pane-subheader">
					<span class="preview-title">
						<CyberIcon name="eye" size={13} />
						<span>{formatInfo.kind === 'csv' ? 'Table Preview' : 'Structured Preview'}</span>
					</span>
					<div class="preview-controls">
						<button
							type="button"
							class="mini-toggle"
							class:toggle-on={previewDark}
							onclick={() => (canvasOverride = !previewDark)}
							title="Toggle preview canvas background"
						>
							{previewDark ? 'Dark Canvas' : 'Light Canvas'}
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

	{#if !dataStats.valid && Boolean(value.trim()) && dataStats.error}
		<div class="inline-validation" role="alert">
			<CyberIcon name="alert" size={14} />
			<span>{dataStats.error}</span>
		</div>
	{/if}

	<!-- Bottom Metrics & Utility Footer -->
	<footer class="editor-footer">
		<div class="metrics mono">
			<span>{lineCount}L · {wordCount}W · {formatBytes(byteCount)}</span>
			<span class="tag-summary" class:tag-error={!dataStats.valid && Boolean(value.trim())}>
				{dataStats.formatLabel} · {dataStats.recordCount} rec · {dataStats.fieldCount} fields
			</span>
		</div>

		<div class="footer-actions">
			<button type="button" class="cyber-btn btn-xs" onclick={handleCopy} disabled={!value}>
				<CyberIcon name={copied ? 'check' : 'copy'} size={13} />
				<span>{copied ? 'Copied' : 'Copy'}</span>
			</button>
			<button type="button" class="cyber-btn btn-xs" onclick={handleDownload} disabled={!value}>
				<CyberIcon name="download" size={13} />
				<span>Export .{formatInfo.ext}</span>
			</button>
			<button type="button" class="cyber-btn cyber-btn-danger btn-xs" onclick={handleClear} disabled={!value}>
				<CyberIcon name="trash" size={13} />
				<span>Clear</span>
			</button>
		</div>
	</footer>
</section>

<style>
	.editor-shell {
		display: flex;
		flex-direction: column;
	}

	.editor-header {
		flex-wrap: wrap;
	}

	.header-left,
	.header-right-controls {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.seg-group,
	.mode-tabs {
		display: inline-flex;
		padding: 3px;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-dim);
		gap: 2px;
	}

	.seg-btn,
	.mode-tab {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		padding: 0.28rem 0.65rem;
		font-family: var(--font-sans);
		font-size: 0.74rem;
		font-weight: 600;
		color: var(--text-secondary);
		background: transparent;
		border: 1px solid transparent;
		border-radius: 6px;
		cursor: pointer;
		transition: all 140ms ease;
	}

	.seg-btn:hover,
	.mode-tab:hover {
		color: var(--text-heading);
		background: var(--bg-hover);
	}

	.seg-btn.active,
	.mode-tab.active {
		color: #ffffff;
		background: linear-gradient(135deg, #0284c7, #2563eb);
		box-shadow: 0 2px 8px rgba(37, 99, 235, 0.24);
	}

	.toolbar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.5rem 0.8rem;
		padding: 0.5rem 0.95rem;
		background: var(--bg-toolbar);
		border-bottom: 1px solid var(--border-dim);
	}

	.toolbar-group,
	.toolbar-actions,
	.preset-pills {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.32rem;
	}

	.tool-caption {
		font-size: 0.7rem;
		font-weight: 600;
		color: var(--text-muted);
		margin-right: 0.15rem;
	}

	.tool-btn {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		height: 27px;
		min-width: 28px;
		padding: 0 0.52rem;
		border-radius: 6px;
		border: 1px solid var(--border-dim);
		background: var(--btn-bg);
		color: var(--text-secondary);
		font-family: var(--font-mono);
		font-size: 0.7rem;
		font-weight: 600;
		cursor: pointer;
		transition: all 120ms ease;
	}

	.preset-pill-btn {
		font-family: var(--font-sans);
		font-size: 0.73rem;
	}

	.tool-btn:hover {
		border-color: var(--cyber-sky);
		color: var(--text-heading);
		background: var(--btn-hover-bg);
	}

	.btn-xs {
		padding: 0.3rem 0.65rem;
		font-size: 0.74rem;
	}

	.editor-stage {
		flex: 1;
		display: grid;
		grid-template-columns: 1fr;
	}

	.editor-stage.split-layout {
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
	}

	.source-pane,
	.preview-pane {
		display: flex;
		flex-direction: column;
		min-width: 0;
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
		padding: 0.35rem 0.85rem;
		font-size: 0.72rem;
		font-weight: 600;
		color: var(--text-secondary);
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
		font-size: 0.68rem;
		color: var(--text-muted);
	}

	.preview-title {
		display: inline-flex;
		align-items: center;
		gap: 0.38rem;
		color: var(--text-primary);
		white-space: nowrap;
	}

	.preview-controls {
		display: flex;
		align-items: center;
		gap: 0.35rem;
	}

	.mini-toggle {
		padding: 0.16rem 0.5rem;
		border-radius: 6px;
		border: 1px solid var(--border-dim);
		background: var(--btn-bg);
		color: var(--text-secondary);
		font-size: 0.68rem;
		font-weight: 600;
		cursor: pointer;
		white-space: nowrap;
	}

	.mini-toggle.toggle-on {
		border-color: var(--cyber-sky);
		color: var(--cyber-cyan);
	}

	.code-frame {
		position: relative;
		flex: 1;
		display: flex;
		height: clamp(340px, 50vh, 500px);
		background: var(--bg-input);
	}

	.line-gutter {
		width: 44px;
		flex-shrink: 0;
		padding: 0.8rem 0.45rem;
		overflow: hidden;
		user-select: none;
		text-align: right;
		font-size: 0.78rem;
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
		height: 100%;
		resize: none;
		border: none;
		outline: none;
		padding: 0.8rem 0.9rem;
		background: transparent;
		color: var(--text-primary);
		font-size: 0.81rem;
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
		height: clamp(340px, 50vh, 500px);
		border: none;
		background: var(--bg-input);
	}

	.inline-validation {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		padding: 0.48rem 0.95rem;
		background: var(--btn-danger-bg);
		border-top: 1px solid var(--btn-danger-border);
		color: var(--status-danger);
		font-size: 0.76rem;
		font-weight: 600;
	}

	.editor-footer {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.55rem;
		padding: 0.55rem 0.95rem;
		background: var(--bg-subheader);
		border-top: 1px solid var(--border-dim);
		border-bottom-left-radius: var(--radius-lg);
		border-bottom-right-radius: var(--radius-lg);
	}

	.metrics {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.45rem 0.9rem;
		font-size: 0.71rem;
		color: var(--text-muted);
	}

	.tag-summary {
		color: var(--status-ok);
		font-weight: 600;
	}

	.tag-summary.tag-error {
		color: var(--status-danger);
	}

	.footer-actions {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	@media (max-width: 960px) {
		.editor-stage.split-layout {
			grid-template-columns: 1fr;
		}
		.split-layout .source-pane {
			border-right: none;
			border-bottom: 1px solid var(--border-dim);
		}
		.code-frame,
		.preview-frame {
			height: 320px;
		}
	}

	@media (max-width: 640px) {
		.header-right-controls {
			width: 100%;
			justify-content: space-between;
		}
		.toolbar {
			padding: 0.5rem 0.75rem;
		}
		.pane-subheader {
			padding: 0.35rem 0.65rem;
		}
		.line-gutter {
			width: 36px;
			padding: 0.7rem 0.3rem;
		}
		.code-textarea {
			padding: 0.7rem;
			font-size: 0.77rem;
		}
		.footer-actions {
			width: 100%;
		}
		.footer-actions .cyber-btn {
			flex: 1 1 auto;
		}
	}
</style>
