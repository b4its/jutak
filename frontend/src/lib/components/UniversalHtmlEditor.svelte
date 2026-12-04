<script lang="ts">
	import { getContext, tick } from 'svelte';
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import type { ToastLevel } from '#lib/components/CyberToastStack.svelte';
	import {
		EDITOR_PRESETS,
		FORMAT_OPTIONS,
		SOURCE_PLACEHOLDER,
		analyzeHtmlDocument,
		buildPreviewSrcDoc,
		detectContentFormat,
		escapeHtml,
		extractBodyHtml,
		formatBytes,
		formatContentByKind,
		getSnippetsForFormat,
		mergeBodyHtml,
		unescapeHtml,
		wrapHtml5Document,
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
	let richEl: HTMLDivElement | null = $state(null);

	let cursorLine = $state(1);
	let cursorCol = $state(1);
	let copied = $state(false);
	let previewDark = $state(true);
	let allowPreviewScripts = $state(false);
	let selectedPresetId = $state('');
	let showLinkBar = $state(false);
	let linkUrlInput = $state('https://');
	let richCanvasDark = $state(true);
	let lastSyncedTheme: 'dark' | 'light' | null = null;

	$effect(() => {
		if (theme !== lastSyncedTheme) {
			lastSyncedTheme = theme;
			const isDark = theme === 'dark';
			previewDark = isDark;
			richCanvasDark = isDark;
		}
	});

	// Track internal edits from contenteditable to avoid clobbering caret position
	let lastRichOutput = '';
	let savedRange: Range | null = null;

	let formatInfo = $derived(detectContentFormat(value, formatSelector));
	let htmlStats = $derived(analyzeHtmlDocument(value));
	let wrapperInfo = $derived(extractBodyHtml(value));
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

	function syncRichDomFromValue() {
		if (!richEl || mode !== 'rich') return;
		const { bodyContent } = extractBodyHtml(value);
		const detected = detectContentFormat(bodyContent);
		if (detected.kind === 'text' && bodyContent.trim().length > 0) {
			richEl.innerText = bodyContent;
		} else {
			richEl.innerHTML = bodyContent;
		}
		lastRichOutput = value;
	}

	$effect(() => {
		if (mode === 'rich' && richEl && value !== lastRichOutput) {
			syncRichDomFromValue();
		}
	});

	async function switchMode(nextMode: EditorMode) {
		if (nextMode === mode) return;
		mode = nextMode;
		await tick();
		if (nextMode === 'rich') {
			syncRichDomFromValue();
			richEl?.focus();
		} else {
			sourceEl?.focus();
			updateCursorStats();
		}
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
		if (mode === 'rich') {
			await switchMode('source');
		}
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
		formatSelector = 'auto';
		if (mode === 'rich') {
			syncRichDomFromValue();
		}
		const msg = `Loaded "${preset.label}" (${formatBytes(preset.content.length)})`;
		emitLog('TEMPLATE', msg);
		notify('info', 'TEMPLATE LOADED', msg);
		selectedPresetId = '';
	}

	function handleBeautify() {
		if (!value.trim()) return;
		const { formatted, note } = formatContentByKind(value, formatInfo.kind);
		value = formatted;
		if (mode === 'rich') {
			syncRichDomFromValue();
		}
		emitLog('FORMAT', note);
		notify(note.toLowerCase().includes('error') ? 'warning' : 'info', 'FORMAT BUFFER', note);
	}

	function handleEscapeToggle(escape: boolean) {
		if (!value) return;
		value = escape ? escapeHtml(value) : unescapeHtml(value);
		const msg = escape ? 'Escaped HTML entities' : 'Unescaped HTML entities';
		emitLog('TRANSFORM', msg);
		notify('info', 'HTML TRANSFORM', msg);
	}

	function wrapAsFullHtml5() {
		if (htmlStats.isFullDoc) return;
		value = wrapHtml5Document(value);
		if (mode === 'rich') {
			syncRichDomFromValue();
		}
		const msg = 'Wrapped buffer in full HTML5 document structure';
		emitLog('HTML5', msg);
		notify('info', 'HTML5 WRAPPED', msg);
	}

	function handleRichInput() {
		if (!richEl) return;
		const nextRaw = mergeBodyHtml(value, richEl.innerHTML);
		lastRichOutput = nextRaw;
		value = nextRaw;
	}

	function saveSelection() {
		const sel = window.getSelection();
		if (sel && sel.rangeCount > 0) {
			savedRange = sel.getRangeAt(0).cloneRange();
		}
	}

	function restoreSelection() {
		if (!savedRange) return;
		const sel = window.getSelection();
		if (sel) {
			sel.removeAllRanges();
			sel.addRange(savedRange);
		}
	}

	function execRichCommand(command: string, commandValue?: string) {
		if (!richEl) return;
		richEl.focus();
		restoreSelection();
		document.execCommand(command, false, commandValue);
		handleRichInput();
	}

	function insertRichHtmlAtCursor(htmlSnippet: string) {
		if (!richEl) return;
		richEl.focus();
		restoreSelection();
		document.execCommand('insertHTML', false, htmlSnippet);
		handleRichInput();
	}

	function openLinkPrompt() {
		saveSelection();
		showLinkBar = !showLinkBar;
	}

	function applyRichLink() {
		const trimmed = linkUrlInput.trim();
		if (!trimmed) {
			showLinkBar = false;
			return;
		}
		execRichCommand('createLink', trimmed);
		showLinkBar = false;
		emitLog('RICH', `Inserted hyperlink -> ${trimmed}`);
	}

	function insertRichTable() {
		insertRichHtmlAtCursor(
			`<table><thead><tr><th>Header 1</th><th>Header 2</th><th>Header 3</th></tr></thead><tbody><tr><td>Cell 1</td><td>Cell 2</td><td>Cell 3</td></tr></tbody></table><p><br></p>`
		);
		emitLog('RICH', 'Inserted 3x2 HTML table');
	}

	function insertRichCodeBlock() {
		insertRichHtmlAtCursor(`<pre><code>// Enter code or HTML snippet</code></pre><p><br></p>`);
	}

	function handleRichPaste(event: ClipboardEvent) {
		// Accept rich HTML clipboard data natively, or plain text as-is
		if (!event.clipboardData) return;
		const htmlData = event.clipboardData.getData('text/html');
		const textData = event.clipboardData.getData('text/plain');

		// If user copies raw HTML source text (no text/html, starts with tag), allow pasting directly as raw HTML!
		if (!htmlData && textData && /^\s*<[a-zA-Z!/?]/.test(textData)) {
			event.preventDefault();
			insertRichHtmlAtCursor(textData);
			emitLog('RICH', 'Pasted raw HTML markup directly into visual composer');
		}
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
		if (richEl) {
			richEl.innerHTML = '';
			lastRichOutput = '';
		}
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
				<span>02 // UNIVERSAL_HTML_&_TEXT_EDITOR</span>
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
			<button
				type="button"
				role="tab"
				aria-selected={mode === 'rich'}
				class="mode-tab"
				class:active={mode === 'rich'}
				onclick={() => switchMode('rich')}
			>
				<CyberIcon name="sparkles" size={14} />
				<span>RICH WYSIWYG</span>
			</button>
		</div>
	</header>

	<!-- Universal Toolbar -->
	<div class="toolbar">
		{#if mode === 'rich'}
			<div class="toolbar-group" aria-label="Rich text formatting">
				<button type="button" class="tool-btn" onclick={() => execRichCommand('formatBlock', 'H1')} title="Heading 1">H1</button>
				<button type="button" class="tool-btn" onclick={() => execRichCommand('formatBlock', 'H2')} title="Heading 2">H2</button>
				<button type="button" class="tool-btn" onclick={() => execRichCommand('formatBlock', 'H3')} title="Heading 3">H3</button>
				<button type="button" class="tool-btn" onclick={() => execRichCommand('formatBlock', 'P')} title="Paragraph">P</button>
				<span class="divider"></span>
				<button type="button" class="tool-btn" onclick={() => execRichCommand('bold')} title="Bold">
					<CyberIcon name="bold" size={14} />
				</button>
				<button type="button" class="tool-btn" onclick={() => execRichCommand('italic')} title="Italic">
					<CyberIcon name="italic" size={14} />
				</button>
				<button type="button" class="tool-btn" onclick={() => execRichCommand('underline')} title="Underline">
					<CyberIcon name="underline" size={14} />
				</button>
				<button type="button" class="tool-btn" onclick={() => execRichCommand('strikeThrough')} title="Strikethrough">
					<CyberIcon name="strike" size={14} />
				</button>
				<span class="divider"></span>
				<button type="button" class="tool-btn" onclick={() => execRichCommand('insertUnorderedList')} title="Bullet List">
					<CyberIcon name="list" size={14} />
				</button>
				<button type="button" class="tool-btn" onclick={() => execRichCommand('insertOrderedList')} title="Numbered List">
					<CyberIcon name="ordered-list" size={14} />
				</button>
				<button type="button" class="tool-btn" onclick={() => execRichCommand('formatBlock', 'BLOCKQUOTE')} title="Blockquote">
					<CyberIcon name="quote" size={14} />
				</button>
				<button type="button" class="tool-btn" onclick={openLinkPrompt} title="Insert Link">
					<CyberIcon name="link" size={14} />
				</button>
				<button type="button" class="tool-btn" onclick={insertRichTable} title="Insert HTML Table">
					<CyberIcon name="table" size={14} />
				</button>
				<button type="button" class="tool-btn" onclick={insertRichCodeBlock} title="Insert Code Block">
					<CyberIcon name="code" size={14} />
				</button>
				<button type="button" class="tool-btn" onclick={() => execRichCommand('insertHorizontalRule')} title="Horizontal Rule">
					HR
				</button>
				<button type="button" class="tool-btn" onclick={() => execRichCommand('removeFormat')} title="Clear Formatting">
					<CyberIcon name="eraser" size={14} />
				</button>
			</div>
		{:else}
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
		{/if}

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

			{#if !htmlStats.isFullDoc && (formatInfo.kind === 'html-frag' || formatInfo.kind === 'text')}
				<button type="button" class="cyber-btn btn-xs" onclick={wrapAsFullHtml5} title="Wrap current content in full HTML5 document">
					WRAP HTML5
				</button>
			{/if}

			<button type="button" class="cyber-btn btn-xs" onclick={handleBeautify} disabled={!value.trim()} title="Format / beautify active format">
				FORMAT
			</button>
			<button type="button" class="cyber-btn cyber-btn-ghost btn-xs" onclick={() => handleEscapeToggle(true)} disabled={!value} title="Escape HTML entities">
				&amp;ESC
			</button>
			<button type="button" class="cyber-btn cyber-btn-ghost btn-xs" onclick={() => handleEscapeToggle(false)} disabled={!value} title="Unescape HTML entities">
				UNESC
			</button>
		</div>
	</div>

	{#if showLinkBar && mode === 'rich'}
		<div class="inline-link-bar">
			<span class="mono link-label">HREF_TARGET:</span>
			<input
				type="url"
				class="cyber-input link-input"
				bind:value={linkUrlInput}
				placeholder="https://example.com"
				onkeydown={(e) => {
					if (e.key === 'Enter') applyRichLink();
					if (e.key === 'Escape') showLinkBar = false;
				}}
			/>
			<button type="button" class="cyber-btn cyber-btn-primary btn-xs" onclick={applyRichLink}>APPLY</button>
			<button type="button" class="cyber-btn cyber-btn-ghost btn-xs" onclick={() => (showLinkBar = false)}>CANCEL</button>
		</div>
	{/if}

	<!-- Main Editor Surface -->
	<div class="editor-stage" class:split-layout={mode === 'split'}>
		{#if mode === 'source' || mode === 'split'}
			<div class="source-pane">
				<div class="pane-subheader mono">
					<span class="pane-title-truncate">RAW UNIVERSAL BUFFER · ALL HTML / TEXT</span>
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
						aria-label="Universal HTML and text editor"
						placeholder={SOURCE_PLACEHOLDER}
						onscroll={syncGutterScroll}
						onkeydown={handleSourceKeyDown}
						onkeyup={updateCursorStats}
						onclick={updateCursorStats}
						oninput={updateCursorStats}
					></textarea>
				</div>
			</div>
		{/if}

		{#if mode === 'split'}
			<div class="preview-pane">
				<div class="pane-subheader mono">
					<span class="preview-title">
						<CyberIcon name="eye" size={13} />
						<span>LIVE SANDBOXED RENDER</span>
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
						<button
							type="button"
							class="mini-toggle mono"
							class:toggle-warn={allowPreviewScripts}
							onclick={() => (allowPreviewScripts = !allowPreviewScripts)}
							title="Toggle JavaScript execution strictly inside opaque sandbox"
						>
							JS: {allowPreviewScripts ? 'SANDBOX ON' : 'ISOLATED OFF'}
						</button>
					</div>
				</div>
				<iframe
					title="Sandboxed HTML Live Preview"
					class="preview-frame"
					sandbox={allowPreviewScripts ? 'allow-scripts' : ''}
					srcdoc={previewSrcDoc}
				></iframe>
			</div>
		{/if}

		{#if mode === 'rich'}
			<div class="rich-pane">
				<div class="pane-subheader mono">
					<span>
						VISUAL RICH HTML COMPOSER
						{#if wrapperInfo.hasWrapper}
							<span class="wrapper-note">(OUTER &lt;HEAD&gt;/&lt;SCRIPT&gt; WRAPPER PRESERVED)</span>
						{/if}
					</span>
					<button
						type="button"
						class="mini-toggle mono"
						class:toggle-on={richCanvasDark}
						onclick={() => (richCanvasDark = !richCanvasDark)}
					>
						CANVAS: {richCanvasDark ? 'CYBER' : 'LIGHT'}
					</button>
				</div>
				<div
					bind:this={richEl}
					contenteditable="true"
					role="textbox"
					aria-multiline="true"
					aria-label="Rich HTML visual editor"
					tabindex="0"
					class="rich-surface"
					class:rich-dark={richCanvasDark}
					class:rich-light={!richCanvasDark}
					data-placeholder="Type formatted content or paste rich HTML from any document or webpage..."
					oninput={handleRichInput}
					onpaste={handleRichPaste}
					onmouseup={saveSelection}
					onkeyup={saveSelection}
				></div>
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
			{#if htmlStats.tagCount > 0}
				<span class="tag-summary">
					TAGS: <strong>{htmlStats.tagCount}</strong>
					{#if htmlStats.uniqueTags.length > 0}
						({htmlStats.uniqueTags.slice(0, 5).map((t) => `<${t}>`).join(' ')}{htmlStats.uniqueTags.length > 5 ? ' +' : ''})
					{/if}
				</span>
			{/if}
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

	.divider {
		width: 1px;
		height: 18px;
		background: var(--border-dim);
		margin: 0 0.2rem;
	}

	.preset-select {
		height: 28px;
		padding: 0 0.5rem;
		border-radius: 5px;
		border: 1px solid var(--border-mid);
		background: var(--bg-input);
		color: var(--cyber-sky);
		font-size: 0.7rem;
		cursor: pointer;
	}

	.preset-select:focus {
		border-color: var(--cyber-cyan);
		outline: none;
	}

	.btn-xs {
		padding: 0.28rem 0.56rem;
		font-size: 0.69rem;
	}

	.inline-link-bar {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.5rem;
		padding: 0.5rem 0.9rem;
		background: var(--bg-toolbar);
		border-bottom: 1px solid var(--border-mid);
	}

	.link-label {
		font-size: 0.71rem;
		color: var(--cyber-cyan);
	}

	.link-input {
		flex: 1;
		min-width: 190px;
		padding: 0.32rem 0.6rem;
		font-size: 0.76rem;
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
	.preview-pane,
	.rich-pane {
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

	.mini-toggle.toggle-warn {
		border-color: var(--status-warn);
		color: var(--status-warn);
		background: rgba(250, 204, 21, 0.12);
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

	.wrapper-note {
		color: var(--cyber-cyan);
		margin-left: 0.35rem;
	}

	.rich-surface {
		flex: 1;
		min-height: 440px;
		max-height: 560px;
		overflow-y: auto;
		padding: 1.15rem 1.25rem;
		outline: none;
		font-family: var(--font-sans);
		font-size: 0.95rem;
		line-height: 1.65;
	}

	.rich-surface.rich-dark {
		background: #040c1f;
		color: #e6f4ff;
	}

	.rich-surface.rich-light {
		background: #ffffff;
		color: #0f172a;
	}

	.rich-surface:empty::before {
		content: attr(data-placeholder);
		color: var(--text-muted);
		pointer-events: none;
	}

	.rich-surface.rich-dark :global(h1),
	.rich-surface.rich-dark :global(h2),
	.rich-surface.rich-dark :global(h3) {
		color: #00e5ff;
		margin-top: 0.7em;
		margin-bottom: 0.35em;
	}

	.rich-surface.rich-light :global(h1),
	.rich-surface.rich-light :global(h2),
	.rich-surface.rich-light :global(h3) {
		color: #1d4ed8;
		margin-top: 0.7em;
		margin-bottom: 0.35em;
	}

	.rich-surface.rich-dark :global(a) {
		color: #38bdf8;
	}

	.rich-surface.rich-light :global(a) {
		color: #2563eb;
	}

	.rich-surface :global(blockquote) {
		margin: 0.75rem 0;
		padding: 0.5rem 0.9rem;
		border-left: 3px solid var(--cyber-cyan);
		background: rgba(14, 165, 233, 0.08);
	}

	.rich-surface.rich-dark :global(pre),
	.rich-surface.rich-dark :global(code) {
		font-family: var(--font-mono);
		background: rgba(15, 36, 82, 0.85);
		padding: 0.15em 0.38em;
		border-radius: 4px;
	}

	.rich-surface.rich-light :global(pre),
	.rich-surface.rich-light :global(code) {
		font-family: var(--font-mono);
		background: #e2e8f0;
		color: #0f172a;
		padding: 0.15em 0.38em;
		border-radius: 4px;
	}

	.rich-surface :global(pre) {
		padding: 0.85rem;
		overflow-x: auto;
	}

	.rich-surface :global(table) {
		width: 100%;
		border-collapse: collapse;
		margin: 0.75rem 0;
	}

	.rich-surface :global(th),
	.rich-surface :global(td) {
		border: 1px solid rgba(56, 189, 248, 0.35);
		padding: 0.45rem 0.65rem;
		text-align: left;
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
		.rich-pane,
		.editor-stage {
			min-height: 320px;
		}
		.code-frame,
		.code-textarea,
		.preview-frame,
		.rich-surface {
			min-height: 320px;
		}
	}

	@media (max-width: 640px) {
		.mode-tabs {
			width: 100%;
			display: grid;
			grid-template-columns: repeat(3, minmax(0, 1fr));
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
