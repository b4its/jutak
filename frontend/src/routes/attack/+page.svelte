<script lang="ts">
	import { getContext } from 'svelte';
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import FileDropzone from '#lib/components/FileDropzone.svelte';
	import UniversalHtmlEditor from '#lib/components/UniversalHtmlEditor.svelte';
	import {
		EDITOR_PRESETS,
		analyzeHtmlDocument,
		computeSha256,
		detectContentFormat,
		formatBytes,
		formatTimestamp,
		getFileExtension,
		readFileAsTextSmart,
		type AttachedFileItem
	} from '#lib/utils/attackHelpers.ts';

	interface TerminalLogEntry {
		id: string;
		time: string;
		level: 'SYS' | 'FILE' | 'EDITOR' | 'STAGE' | 'WARN' | string;
		message: string;
	}

	const themeCtx = getContext<{ readonly current: 'dark' | 'light'; toggle: () => void } | undefined>(
		'jutak-theme'
	);

	let attachedFiles: AttachedFileItem[] = $state([]);
	let editorContent = $state(EDITOR_PRESETS[0].content);
	let activeFilename: string | null = $state(null);
	let loadingFileId: string | null = $state(null);
	let targetLabel = $state('session-alpha-01');
	let noticeBanner: string | null = $state(null);
	let editorSha256 = $state('calculating...');
	let lastStagedDigest: string | null = $state(null);

	let logs: TerminalLogEntry[] = $state([
		{
			id: 'init-1',
			time: formatTimestamp(),
			level: 'SYS',
			message: 'JUTAK Attack Terminal initialized on route /attack'
		},
		{
			id: 'init-2',
			time: formatTimestamp(),
			level: 'EDITOR',
			message: 'Universal HTML & Text buffer ready (Source / Split Preview / Rich WYSIWYG)'
		}
	]);

	let formatInfo = $derived(detectContentFormat(editorContent));
	let htmlAnalysis = $derived(analyzeHtmlDocument(editorContent));
	let editorByteSize = $derived(new TextEncoder().encode(editorContent).length);
	let totalAttachedBytes = $derived(attachedFiles.reduce((acc, f) => acc + f.size, 0));

	$effect(() => {
		const snapshot = editorContent;
		let cancelled = false;
		computeSha256(snapshot).then((digest) => {
			if (!cancelled) {
				editorSha256 = digest;
			}
		});
		return () => {
			cancelled = true;
		};
	});

	function appendLog(level: string, message: string) {
		const entry: TerminalLogEntry = {
			id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
			time: formatTimestamp(),
			level,
			message
		};
		logs = [...logs.slice(-79), entry];
	}

	async function handleAddFiles(newFiles: File[]) {
		const createdItems: AttachedFileItem[] = [];

		for (const file of newFiles) {
			const id = `${file.name}-${file.size}-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
			let sha256 = '';
			try {
				const buf = await file.arrayBuffer();
				sha256 = await computeSha256(buf);
			} catch {
				sha256 = '';
			}

			createdItems.push({
				id,
				file,
				name: file.name,
				size: file.size,
				type: file.type,
				extension: getFileExtension(file.name),
				sha256,
				addedAt: formatTimestamp()
			});

			appendLog('FILE', `Queued "${file.name}" (${formatBytes(file.size)}, ${file.type || 'generic'})`);
		}

		attachedFiles = [...attachedFiles, ...createdItems];
	}

	function handleRemoveFile(id: string) {
		const target = attachedFiles.find((f) => f.id === id);
		attachedFiles = attachedFiles.filter((f) => f.id !== id);
		if (target) {
			appendLog('FILE', `Removed "${target.name}" from queue`);
			if (activeFilename === target.name) {
				activeFilename = null;
			}
		}
	}

	function handleClearFiles() {
		const count = attachedFiles.length;
		attachedFiles = [];
		activeFilename = null;
		appendLog('FILE', `Cleared ${count} queued file(s)`);
	}

	async function handleLoadToEditor(item: AttachedFileItem, mode: 'replace' | 'append') {
		loadingFileId = item.id;
		noticeBanner = null;

		try {
			const { text, isBinaryLikely } = await readFileAsTextSmart(item.file);
			if (mode === 'append' && editorContent.trim().length > 0) {
				editorContent = `${editorContent.replace(/\s*$/, '')}\n\n${text}`;
				appendLog('EDITOR', `Appended "${item.name}" (${formatBytes(item.size)}) to active buffer`);
			} else {
				editorContent = text;
				activeFilename = item.name;
				appendLog('EDITOR', `Loaded "${item.name}" (${formatBytes(item.size)}) into editor`);
			}

			if (isBinaryLikely) {
				noticeBanner = `"${item.name}" appears to contain binary bytes. Showing UTF-8 decoded preview in editor while original file bytes stay intact in queue.`;
				appendLog('WARN', `Binary byte signature detected in "${item.name}"`);
			}
		} catch (err) {
			const reason = err instanceof Error ? err.message : 'Unable to read file';
			noticeBanner = `Failed to read "${item.name}": ${reason}`;
			appendLog('WARN', `Read error on "${item.name}": ${reason}`);
		} finally {
			loadingFileId = null;
		}
	}

	async function handleStageBundle() {
		const digest = await computeSha256(editorContent);
		lastStagedDigest = digest;
		const sessionName = targetLabel.trim() || 'unnamed-session';
		appendLog(
			'STAGE',
			`Verified bundle [${sessionName}] · ${attachedFiles.length} file(s) (${formatBytes(totalAttachedBytes)}) + ${formatInfo.label} buffer (${formatBytes(editorByteSize)}) · SHA256:${digest.slice(0, 12)}`
		);
	}

	function handleResetWorkspace() {
		attachedFiles = [];
		editorContent = '';
		activeFilename = null;
		noticeBanner = null;
		lastStagedDigest = null;
		appendLog('SYS', 'Workspace buffers reset to clean standby state');
	}

	function clearLogs() {
		logs = [
			{
				id: `clr-${Date.now()}`,
				time: formatTimestamp(),
				level: 'SYS',
				message: 'Terminal event stream cleared'
			}
		];
	}
</script>

<svelte:head>
	<title>JUTAK // Attack Console (/attack)</title>
</svelte:head>

<div class="attack-page">
	<!-- Top Command Telemetry Header -->
	<section class="cyber-panel command-banner" aria-label="Attack route command header">
		<div class="command-top">
			<div class="prompt-block">
				<div class="cli-line mono">
					<span class="cli-user">root@jutak</span><span class="cli-sep">:</span><span class="cli-route">~/routes/attack</span><span class="cli-dollar">$</span>
					<span class="cli-cmd">attack-console --mode=universal-html --ingest=any</span>
					<span class="terminal-cursor" aria-hidden="true"></span>
				</div>
				<h1 class="page-title">Attack Payload &amp; Universal HTML Terminal</h1>
				<p class="page-subtitle">
					Upload any payload files and author, paste, inspect, or visually compose raw HTML5, scripts, styles, SVG, JSON, or plain text.
				</p>
			</div>

			<div class="command-controls">
				<div class="session-field">
					<label for="session-tag" class="field-label mono">SESSION / TARGET TAG</label>
					<input
						id="session-tag"
						type="text"
						class="cyber-input"
						bind:value={targetLabel}
						placeholder="e.g. target-node-01"
					/>
				</div>

				<div class="command-buttons">
					<button type="button" class="cyber-btn cyber-btn-primary" onclick={handleStageBundle}>
						<CyberIcon name="play" size={14} />
						<span>STAGE &amp; VERIFY</span>
					</button>
					<button type="button" class="cyber-btn cyber-btn-danger" onclick={handleResetWorkspace}>
						<CyberIcon name="trash" size={14} />
						<span>RESET</span>
					</button>
				</div>
			</div>
		</div>

		<div class="telemetry-strip mono">
			<span class="cyber-badge cyber-badge-cyan">ROUTE: /attack</span>
			<span class="cyber-badge">FILES: {attachedFiles.length} ({formatBytes(totalAttachedBytes)})</span>
			<span class="cyber-badge">BUFFER: {formatBytes(editorByteSize)}</span>
			<span class="cyber-badge">FORMAT: {formatInfo.label}</span>
			{#if lastStagedDigest}
				<span class="cyber-badge cyber-badge-cyan">
					STAGED #{lastStagedDigest.slice(0, 10)}
				</span>
			{/if}
		</div>
	</section>

	{#if noticeBanner}
		<div class="cyber-panel notice-bar" role="status">
			<span class="mono notice-tag">[NOTICE]</span>
			<span class="notice-text">{noticeBanner}</span>
			<button
				type="button"
				class="cyber-btn cyber-btn-ghost btn-dismiss"
				onclick={() => (noticeBanner = null)}
			>
				DISMISS
			</button>
		</div>
	{/if}

	<!-- Main Dual Workspace Grid -->
	<div class="workspace-grid">
		<div class="left-rail">
			<FileDropzone
				files={attachedFiles}
				{loadingFileId}
				onAddFiles={handleAddFiles}
				onRemoveFile={handleRemoveFile}
				onClearFiles={handleClearFiles}
				onLoadToEditor={handleLoadToEditor}
			/>

			<!-- Payload Structural Telemetry Card -->
			<section class="cyber-panel telemetry-panel" aria-labelledby="telemetry-heading">
				<header class="cyber-panel-header">
					<div class="terminal-label" id="telemetry-heading">
						<CyberIcon name="shield" size={15} />
						<span>03 // PAYLOAD_INSPECTOR</span>
					</div>
					<span class="cyber-badge">{htmlAnalysis.isFullDoc ? 'FULL DOC' : 'FRAGMENT / RAW'}</span>
				</header>

				<div class="telemetry-body">
					<div class="stat-grid">
						<div class="stat-tile">
							<span class="stat-label mono">HTML TAGS</span>
							<span class="stat-val mono">{htmlAnalysis.tagCount}</span>
						</div>
						<div class="stat-tile">
							<span class="stat-label mono">&lt;SCRIPT&gt;</span>
							<span class="stat-val mono">{htmlAnalysis.scriptCount}</span>
						</div>
						<div class="stat-tile">
							<span class="stat-label mono">&lt;STYLE&gt;</span>
							<span class="stat-val mono">{htmlAnalysis.styleCount}</span>
						</div>
						<div class="stat-tile">
							<span class="stat-label mono">&lt;FORM&gt; / &lt;IFRAME&gt;</span>
							<span class="stat-val mono">{htmlAnalysis.formCount} / {htmlAnalysis.iframeCount}</span>
						</div>
					</div>

					<div class="digest-box">
						<span class="digest-label mono">BUFFER SHA-256 DIGEST</span>
						<code class="digest-value mono" title={editorSha256}>
							{editorSha256}
						</code>
					</div>

					{#if htmlAnalysis.uniqueTags.length > 0}
						<div class="tag-cloud">
							<span class="digest-label mono">DETECTED ELEMENTS</span>
							<div class="tag-list">
								{#each htmlAnalysis.uniqueTags as tag (tag)}
									<span class="tag-pill mono">&lt;{tag}&gt;</span>
								{/each}
							</div>
						</div>
					{/if}
				</div>
			</section>
		</div>

		<div class="editor-column">
			<UniversalHtmlEditor
				bind:value={editorContent}
				{activeFilename}
				theme={themeCtx?.current ?? 'dark'}
				onLog={appendLog}
			/>
		</div>
	</div>

	<!-- Terminal Event Log Stream -->
	<section class="cyber-panel log-panel" aria-labelledby="log-heading">
		<header class="cyber-panel-header">
			<div class="terminal-label" id="log-heading">
				<CyberIcon name="terminal" size={15} />
				<span>04 // TERMINAL_EVENT_LOG</span>
			</div>
			<button type="button" class="cyber-btn cyber-btn-ghost btn-clear-log" onclick={clearLogs}>
				CLEAR LOG
			</button>
		</header>

		<div class="log-stream mono" role="log" aria-live="polite">
			{#each logs as entry (entry.id)}
				<div class="log-line">
					<span class="log-time">[{entry.time}]</span>
					<span
						class="log-level"
						class:lvl-warn={entry.level === 'WARN'}
						class:lvl-stage={entry.level === 'STAGE'}
						class:lvl-file={entry.level === 'FILE'}
					>
						[{entry.level}]
					</span>
					<span class="log-msg">{entry.message}</span>
				</div>
			{/each}
		</div>
	</section>
</div>

<style>
	.attack-page {
		display: flex;
		flex-direction: column;
		gap: 1.05rem;
	}

	.command-banner {
		padding: 1.1rem 1.25rem;
		display: flex;
		flex-direction: column;
		gap: 0.9rem;
		background: var(--bg-panel-banner);
		border-color: var(--border-mid);
	}

	.command-top {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 1rem 1.5rem;
	}

	.prompt-block {
		flex: 1 1 420px;
		min-width: 0;
	}

	.cli-line {
		font-size: 0.78rem;
		margin-bottom: 0.35rem;
		word-break: break-word;
	}

	.cli-user {
		color: var(--cyber-cyan);
		font-weight: 700;
	}

	.cli-sep {
		color: var(--text-muted);
	}

	.cli-route {
		color: var(--cyber-sky);
		font-weight: 600;
	}

	.cli-dollar {
		color: var(--cyber-cyan);
		margin: 0 0.45rem 0 0.25rem;
	}

	.cli-cmd {
		color: var(--text-secondary);
	}

	.page-title {
		margin: 0 0 0.25rem;
		font-size: clamp(1.26rem, 2.4vw, 1.78rem);
		font-weight: 700;
		letter-spacing: -0.02em;
		color: var(--text-heading);
	}

	.page-subtitle {
		margin: 0;
		font-size: 0.89rem;
		color: var(--text-secondary);
		max-width: 68ch;
	}

	.command-controls {
		display: flex;
		align-items: flex-end;
		flex-wrap: wrap;
		gap: 0.75rem;
		flex: 0 1 auto;
	}

	.session-field {
		display: flex;
		flex-direction: column;
		gap: 0.28rem;
		min-width: 210px;
	}

	.field-label {
		font-size: 0.66rem;
		letter-spacing: 0.08em;
		color: var(--text-muted);
	}

	.command-buttons {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.telemetry-strip {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.45rem;
		padding-top: 0.75rem;
		border-top: 1px solid var(--border-subtle);
	}

	.notice-bar {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.65rem;
		padding: 0.68rem 1rem;
		border-color: var(--notice-border);
		background: var(--notice-bg);
	}

	.notice-tag {
		font-size: 0.75rem;
		font-weight: 700;
		color: var(--status-warn);
	}

	.notice-text {
		flex: 1;
		font-size: 0.84rem;
		color: var(--notice-text);
	}

	.btn-dismiss {
		padding: 0.25rem 0.6rem;
		font-size: 0.7rem;
	}

	.workspace-grid {
		display: grid;
		grid-template-columns: minmax(330px, 400px) minmax(0, 1fr);
		gap: 1.05rem;
		align-items: start;
	}

	.left-rail {
		display: flex;
		flex-direction: column;
		gap: 1.05rem;
		min-width: 0;
	}

	.editor-column {
		min-width: 0;
	}

	.telemetry-body {
		padding: 0.95rem 1rem;
		display: flex;
		flex-direction: column;
		gap: 0.85rem;
	}

	.stat-grid {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.55rem;
	}

	.stat-tile {
		display: flex;
		flex-direction: column;
		gap: 0.18rem;
		padding: 0.6rem 0.72rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-dim);
	}

	.stat-label {
		font-size: 0.64rem;
		letter-spacing: 0.06em;
		color: var(--text-muted);
	}

	.stat-val {
		font-size: 0.98rem;
		font-weight: 700;
		color: var(--cyber-cyan);
	}

	.digest-box {
		display: flex;
		flex-direction: column;
		gap: 0.28rem;
		padding: 0.62rem 0.72rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-dim);
	}

	.digest-label {
		font-size: 0.64rem;
		letter-spacing: 0.06em;
		color: var(--text-muted);
	}

	.digest-value {
		font-size: 0.7rem;
		color: var(--cyber-sky);
		word-break: break-all;
		line-height: 1.4;
	}

	.tag-cloud {
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
	}

	.tag-list {
		display: flex;
		flex-wrap: wrap;
		gap: 0.32rem;
	}

	.tag-pill {
		padding: 0.16rem 0.44rem;
		border-radius: 4px;
		font-size: 0.68rem;
		background: var(--badge-cyan-bg);
		border: 1px solid var(--badge-cyan-border);
		color: var(--text-secondary);
	}

	.btn-clear-log {
		padding: 0.26rem 0.6rem;
		font-size: 0.68rem;
	}

	.log-stream {
		padding: 0.75rem 1rem;
		max-height: 175px;
		overflow-y: auto;
		display: flex;
		flex-direction: column;
		gap: 0.3rem;
		background: var(--bg-log);
		border-bottom-left-radius: var(--radius-lg);
		border-bottom-right-radius: var(--radius-lg);
		font-size: 0.74rem;
	}

	.log-line {
		display: flex;
		align-items: baseline;
		flex-wrap: wrap;
		gap: 0.45rem;
		line-height: 1.45;
	}

	.log-time {
		color: var(--text-muted);
	}

	.log-level {
		color: var(--cyber-sky);
		font-weight: 700;
	}

	.log-level.lvl-file {
		color: var(--cyber-blue);
	}

	.log-level.lvl-stage {
		color: var(--cyber-cyan);
	}

	.log-level.lvl-warn {
		color: var(--status-warn);
	}

	.log-msg {
		color: var(--text-primary);
		word-break: break-word;
	}

	@media (max-width: 1180px) {
		.workspace-grid {
			grid-template-columns: 1fr;
		}
		.left-rail {
			display: grid;
			grid-template-columns: repeat(2, minmax(0, 1fr));
			align-items: start;
		}
	}

	@media (max-width: 760px) {
		.left-rail {
			grid-template-columns: 1fr;
		}
		.command-controls {
			width: 100%;
		}
		.session-field {
			flex: 1 1 100%;
			min-width: 0;
		}
		.command-buttons {
			width: 100%;
		}
		.command-buttons .cyber-btn {
			flex: 1 1 auto;
		}
	}

	@media (max-width: 640px) {
		.command-banner {
			padding: 0.9rem;
		}
		.telemetry-body {
			padding: 0.85rem;
		}
		.log-stream {
			padding: 0.65rem 0.85rem;
			font-size: 0.7rem;
		}
	}

	@media (max-width: 360px) {
		.stat-grid {
			grid-template-columns: 1fr;
		}
	}
</style>
