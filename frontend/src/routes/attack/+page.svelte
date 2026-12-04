<script lang="ts">
	import { getContext, onDestroy, onMount } from 'svelte';
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import type { ToastLevel } from '#lib/components/CyberToastStack.svelte';
	import FileDropzone from '#lib/components/FileDropzone.svelte';
	import FilePreviewStage from '#lib/components/FilePreviewStage.svelte';
	import UniversalHtmlEditor from '#lib/components/UniversalHtmlEditor.svelte';
	import {
		EDITOR_PRESETS,
		aggregateUploaderAnalysis,
		analyzeCsvJsonContent,
		computeSha256,
		detectContentFormat,
		fetchRustHealth,
		formatBytes,
		formatTimestamp,
		getFileExtension,
		inspectAndPrepareFile,
		isAllowedCsvJsonFile,
		uploadFilesInParallel,
		uploadTextEditorPayload,
		type AttackSessionMode,
		type AttachedFileItem,
		type DroppedFileEntry,
		type FormatSelector,
		type ParallelUploadProgress,
		type RustHealthStatus,
		type SessionSubmissionReceipt
	} from '#lib/utils/attackHelpers.ts';

	interface TerminalLogEntry {
		id: string;
		time: string;
		level: 'SYS' | 'FILE' | 'EDITOR' | 'SUBMIT' | 'SESSION' | 'WARN' | string;
		message: string;
	}

	const themeCtx = getContext<{ readonly current: 'dark' | 'light'; toggle: () => void } | undefined>(
		'jutak-theme'
	);
	const toastCtx = getContext<{
		push: (input: { level?: ToastLevel; title: string; message: string; durationMs?: number }) => void;
	} | undefined>('jutak-toast');

	function notify(level: ToastLevel, title: string, message: string, durationMs = 4200) {
		toastCtx?.push({ level, title, message, durationMs });
	}

	// Dual-session state: 'editor' (Text Editor ON, File Uploader OFF) | 'uploader' (File Uploader ON, Text Editor OFF)
	let activeSession: AttackSessionMode = $state('editor');
	let targetLabel = $state('session-alpha-01');

	// Session A: Text Editor state
	let editorContent = $state(EDITOR_PRESETS[0].content);
	let editorFormatSelector: FormatSelector = $state('auto');
	let editorSha256 = $state('calculating...');
	let editorReceipt: SessionSubmissionReceipt | null = $state(null);
	let isSubmittingEditor = $state(false);
	let editorErrorMsg: string | null = $state(null);

	// Session B: File Uploader state
	let attachedFiles: AttachedFileItem[] = $state([]);
	let selectedFileId: string | null = $state(null);
	let uploaderManifestSha256 = $state('no-files-queued');
	let uploaderReceipt: SessionSubmissionReceipt | null = $state(null);
	let rustHealth: RustHealthStatus | null = $state(null);
	let isUploadingToRust = $state(false);
	let uploadProgress: ParallelUploadProgress | null = $state(null);
	let uploadErrorMsg: string | null = $state(null);
	let uploadAbortController: AbortController | null = null;
	const preparingIds = new Set<string>();

	let logs: TerminalLogEntry[] = $state([
		{
			id: 'init-1',
			time: formatTimestamp(),
			level: 'SYS',
			message: 'JUTAK Attack Console mounted on /attack'
		},
		{
			id: 'init-2',
			time: formatTimestamp(),
			level: 'SESSION',
			message: 'Active session: TEXT EDITOR (File Uploader OFF)'
		}
	]);

	// Session-scoped Text Editor derived analysis
	let editorFormatInfo = $derived(detectContentFormat(editorContent, editorFormatSelector));
	let editorDataAnalysis = $derived(analyzeCsvJsonContent(editorContent, editorFormatSelector));
	let editorByteSize = $derived(new TextEncoder().encode(editorContent).length);
	let editorLineCount = $derived(editorContent === '' ? 0 : editorContent.split('\n').length);

	// Session-scoped File Uploader derived analysis
	let uploaderStats = $derived(aggregateUploaderAnalysis(attachedFiles));
	let inspectedFile = $derived(
		selectedFileId ? (attachedFiles.find((f) => f.id === selectedFileId) ?? null) : null
	);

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

	$effect(() => {
		if (attachedFiles.length === 0) {
			uploaderManifestSha256 = 'no-files-queued';
			return;
		}
		// Keep manifest hash fast even when 100k+ files are queued
		const sample =
			attachedFiles.length <= 2000
				? attachedFiles
				: [...attachedFiles.slice(0, 1000), ...attachedFiles.slice(-1000)];
		const manifest = `${attachedFiles.length}|${sample
			.map((item) => `${item.relativePath || item.name}:${item.size}:${item.sha256}`)
			.join('|')}`;

		let cancelled = false;
		computeSha256(manifest).then((digest) => {
			if (!cancelled) {
				uploaderManifestSha256 = digest;
			}
		});
		return () => {
			cancelled = true;
		};
	});

	async function refreshRustHealth(announce = false) {
		rustHealth = await fetchRustHealth();
		if (announce) {
			if (rustHealth?.ok) {
				notify(
					'success',
					'RUST ENGINE ONLINE',
					`Connected to ${rustHealth.engine} (${rustHealth.max_concurrent_io} IO workers).`
				);
			} else {
				notify(
					'error',
					'RUST ENGINE OFFLINE',
					'Backend server is unreachable on /api/health (port 8080).'
				);
			}
		}
	}

	onMount(() => {
		refreshRustHealth(false);
		const retryTimer = window.setTimeout(() => {
			if (!rustHealth?.ok) refreshRustHealth(false);
		}, 1800);
		const handleFocus = () => {
			if (!rustHealth?.ok) refreshRustHealth(false);
		};
		window.addEventListener('focus', handleFocus);
		return () => {
			window.clearTimeout(retryTimer);
			window.removeEventListener('focus', handleFocus);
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

	function setSession(next: AttackSessionMode) {
		if (next === activeSession) return;
		activeSession = next;
		if (next === 'editor') {
			appendLog('SESSION', 'Switched to TEXT EDITOR session (File Uploader turned OFF)');
			notify('info', 'SESSION: TEXT EDITOR', 'Text Editor active. File Uploader turned OFF.', 2800);
		} else {
			appendLog('SESSION', 'Switched to FILE UPLOADER session (Text Editor turned OFF)');
			notify('info', 'SESSION: FILE UPLOADER', 'File Uploader active. Text Editor turned OFF.', 2800);
		}
	}

	function toggleSessionSwitch() {
		setSession(activeSession === 'editor' ? 'uploader' : 'editor');
	}

	onDestroy(() => {
		uploadAbortController?.abort();
	});

	async function ensureFilesPrepared(ids: string[]) {
		const toPrepare = ids.filter((id) => {
			if (preparingIds.has(id)) return false;
			const found = attachedFiles.find((f) => f.id === id);
			return Boolean(found && found.status === 'queued');
		});

		if (toPrepare.length === 0) return;

		for (const id of toPrepare) {
			preparingIds.add(id);
		}

		const prepSet = new Set(toPrepare);
		attachedFiles = attachedFiles.map((item) =>
			prepSet.has(item.id) ? { ...item, status: 'analyzing' } : item
		);

		let cursor = 0;
		const workerCount = Math.min(4, toPrepare.length);

		async function runWorker() {
			while (cursor < toPrepare.length) {
				const targetId = toPrepare[cursor++];
				const currentItem = attachedFiles.find((f) => f.id === targetId);
				if (!currentItem) {
					preparingIds.delete(targetId);
					continue;
				}

				const prepared = await inspectAndPrepareFile(currentItem.file);
				preparingIds.delete(targetId);

				const stillPresent = attachedFiles.some((f) => f.id === targetId);
				if (!stillPresent) {
					continue;
				}

				attachedFiles = attachedFiles.map((item) =>
					item.id === targetId
						? {
								...item,
								status: 'ready',
								sha256: prepared.sha256,
								previewKind: prepared.previewKind,
								previewText: prepared.previewText,
								hexPreview: prepared.hexPreview,
								analysis: prepared.analysis
							}
						: item
				);
			}
		}

		await Promise.all(Array.from({ length: workerCount }, () => runWorker()));
	}

	async function handleAddFiles(entries: DroppedFileEntry[]) {
		if (entries.length === 0) return;

		const accepted: DroppedFileEntry[] = [];
		const rejected: DroppedFileEntry[] = [];
		for (const entry of entries) {
			if (isAllowedCsvJsonFile(entry.file.name)) {
				accepted.push(entry);
			} else {
				rejected.push(entry);
			}
		}

		if (rejected.length > 0) {
			const sampleNames = rejected
				.slice(0, 3)
				.map((r) => r.file.name)
				.join(', ');
			const moreNote = rejected.length > 3 ? ` (+${rejected.length - 3} more)` : '';
			const rejectMsg = `Rejected ${rejected.length} unsupported file(s): ${sampleNames}${moreNote}. Only CSV (.csv) and JSON (.json) files are allowed.`;
			appendLog('WARN', rejectMsg);
			notify(
				accepted.length === 0 ? 'error' : 'warning',
				'UNSUPPORTED FORMAT REJECTED',
				rejectMsg,
				6000
			);
			if (accepted.length === 0) {
				uploadErrorMsg = rejectMsg;
				return;
			}
		}

		const now = Date.now();
		const addedAt = formatTimestamp();
		const queuedItems: AttachedFileItem[] = accepted.map(({ file, relativePath }, idx) => {
			const id = `${file.name}-${file.size}-${now}-${idx}-${Math.random().toString(36).slice(2, 6)}`;
			const ext = getFileExtension(file.name);
			const formatKind = ext === 'CSV' ? 'csv' : 'json';
			return {
				id,
				file,
				name: file.name,
				relativePath,
				size: file.size,
				type: file.type,
				extension: ext,
				sha256: '',
				addedAt,
				status: 'queued',
				previewKind: 'data-text',
				previewText: '',
				hexPreview: '',
				analysis: {
					valid: true,
					formatLabel: formatKind === 'csv' ? 'QUEUED CSV' : 'QUEUED JSON',
					formatKind,
					recordCount: 0,
					fieldCount: 0,
					fields: [],
					isBinaryLikely: false,
					lineCount: 0,
					inspected: false
				}
			};
		});

		attachedFiles = [...attachedFiles, ...queuedItems];
		uploadErrorMsg = null;
		const addedBytes = queuedItems.reduce((sum, item) => sum + item.size, 0);
		appendLog('FILE', `Queued ${queuedItems.length} CSV/JSON file(s) instantaneously`);
		notify(
			'info',
			'FILES ADDED TO LIST',
			`Queued ${queuedItems.length} CSV/JSON file(s) (${formatBytes(addedBytes)}) · Total: ${attachedFiles.length} file(s).`
		);
	}

	function handleRemoveFile(id: string) {
		const target = attachedFiles.find((f) => f.id === id);
		attachedFiles = attachedFiles.filter((f) => f.id !== id);
		if (selectedFileId === id) {
			selectedFileId = null;
		}
		if (attachedFiles.length === 0) {
			uploaderReceipt = null;
		}
		if (target) {
			appendLog('FILE', `Removed "${target.name}" from File Uploader list`);
			notify('warning', 'FILE DELETED', `Removed "${target.name}" from upload list.`);
		}
	}

	function handleRemoveFiles(ids: string[]) {
		if (ids.length === 0) return;
		const removeSet = new Set(ids);
		const removedCount = attachedFiles.filter((item) => removeSet.has(item.id)).length;

		attachedFiles = attachedFiles.filter((f) => !removeSet.has(f.id));
		if (selectedFileId && removeSet.has(selectedFileId)) {
			selectedFileId = null;
		}
		if (attachedFiles.length === 0) {
			uploaderReceipt = null;
		}
		appendLog('FILE', `Deleted ${removedCount} selected file(s) from File Uploader list`);
		notify(
			'warning',
			'SELECTED FILES DELETED',
			`Deleted ${removedCount} selected file(s). Remaining: ${attachedFiles.length} file(s).`
		);
	}

	function handleClearFiles() {
		const count = attachedFiles.length;
		attachedFiles = [];
		selectedFileId = null;
		uploaderReceipt = null;
		uploadProgress = null;
		uploadErrorMsg = null;
		appendLog('FILE', `Cleared ${count} file(s) from File Uploader session`);
		notify('warning', 'UPLOAD LIST CLEARED', `Cleared ${count} file(s) from File Uploader.`);
	}

	function handleResetEditorSession() {
		editorContent = '';
		editorReceipt = null;
		editorErrorMsg = null;
		appendLog('EDITOR', 'Reset Text Editor session buffer');
		notify('warning', 'TEXT EDITOR RESET', 'Cleared Text Editor buffer and receipt.');
	}

	async function ensureRustReady(mode: 'editor' | 'uploader'): Promise<boolean> {
		const liveHealth = await fetchRustHealth();
		rustHealth = liveHealth;
		if (liveHealth?.ok) return true;

		const offlineMsg =
			'Rust backend server (port 8080) is OFFLINE. Jalankan backend Rust (./backend/target/release/backend atau cargo run) lalu klik PING.';
		if (mode === 'editor') {
			editorReceipt = null;
			editorErrorMsg = offlineMsg;
		} else {
			uploaderReceipt = null;
			uploadProgress = null;
			uploadErrorMsg = offlineMsg;
		}
		appendLog('WARN', 'Upload aborted: Rust backend engine on port 8080 is OFFLINE');
		notify(
			'error',
			'RUST ENGINE OFFLINE',
			'Cannot upload: Rust backend on port 8080 is unreachable.',
			6000
		);
		return false;
	}

	function formatMediaTypeFolders(typeDirs: string[]): string {
		if (typeDirs.length === 0) return 'media/';
		const shown = typeDirs.slice(0, 4).map((t) => `media/${t}`);
		return typeDirs.length > 4 ? `${shown.join(', ')} (+${typeDirs.length - 4} more)` : shown.join(', ');
	}

	async function handleSubmitTextEditor() {
		if (!editorContent.trim() || isSubmittingEditor) return;
		if (!editorDataAnalysis.valid) {
			const invalidMsg =
				editorDataAnalysis.error || 'Only valid CSV or JSON data is allowed.';
			editorReceipt = null;
			editorErrorMsg = invalidMsg;
			appendLog('WARN', `Text editor validation rejected: ${invalidMsg}`);
			notify('error', 'INVALID FORMAT', invalidMsg, 6000);
			return;
		}
		if (!(await ensureRustReady('editor'))) return;

		const target = targetLabel.trim() || 'session-alpha-01';
		isSubmittingEditor = true;
		editorErrorMsg = null;

		try {
			const fallbackDigest = await computeSha256(editorContent);
			const { filename, format, response } = await uploadTextEditorPayload(
				editorContent,
				target,
				editorFormatSelector
			);
			const savedMeta = response.files?.[0];
			const savedRel = savedMeta?.relative_path || `${format.ext}/${filename}`;
			const digest = savedMeta?.sha256 || fallbackDigest;
			const summary = `${format.label} · ${formatBytes(savedMeta?.bytes ?? editorByteSize)} · ${editorDataAnalysis.recordCount} rec -> media/${savedRel}`;

			editorReceipt = {
				id: `ed-${Date.now()}`,
				session: 'editor',
				target,
				summary,
				digest,
				submittedAt: formatTimestamp()
			};

			appendLog(
				'SUBMIT',
				`[TEXT EDITOR UPLOADED] ${filename} -> media/${savedRel} · SHA256:${digest.slice(0, 12)}`
			);
			notify(
				'success',
				'TEXT EDITOR SUBMITTED',
				`Saved ${filename} -> media/${savedRel} (${format.label}).`,
				5200
			);
			await refreshRustHealth(false);
		} catch (err) {
			editorReceipt = null;
			const msg = err instanceof Error ? err.message : 'Unable to upload editor buffer to Rust';
			editorErrorMsg = msg;
			appendLog('WARN', `Text editor upload failed: ${msg}`);
			notify('error', 'UPLOAD FAILED', msg, 6000);
		} finally {
			isSubmittingEditor = false;
		}
	}

	async function handleSubmitFileUploader() {
		if (attachedFiles.length === 0 || isUploadingToRust) return;
		if (!(await ensureRustReady('uploader'))) return;

		const target = targetLabel.trim() || 'session-alpha-01';
		const controller = new AbortController();
		uploadAbortController = controller;
		isUploadingToRust = true;
		uploadErrorMsg = null;
		uploadProgress = {
			uploadedFiles: 0,
			failedFiles: 0,
			uploadedBytes: 0,
			totalFiles: attachedFiles.length,
			totalBytes: uploaderStats.totalBytes,
			completedBatches: 0,
			totalBatches: Math.ceil(attachedFiles.length / 64),
			throughputMbS: 0,
			targetDir: '',
			typeDirs: [],
			errors: []
		};

		appendLog(
			'SUBMIT',
			`Streaming ${attachedFiles.length} file(s) (${formatBytes(uploaderStats.totalBytes)}) to Rust engine -> media/<type>/`
		);

		try {
			const result = await uploadFilesInParallel(attachedFiles, target, {
				concurrency: 6,
				signal: controller.signal,
				onProgress: (prog) => {
					uploadProgress = prog;
				}
			});

			uploadProgress = result;

			if (result.uploadedFiles === 0 && result.failedFiles > 0) {
				const reason = result.errors[0] ?? 'Rust backend server is unreachable on port 8080';
				uploaderReceipt = null;
				uploadErrorMsg = `${result.failedFiles} file(s) failed: ${reason}`;
				appendLog('WARN', `Rust upload failed: 0/${result.totalFiles} saved (${reason})`);
				notify(
					'error',
					'UPLOAD FAILED',
					`0/${result.totalFiles} file(s) saved. ${reason}`,
					6500
				);
			} else {
				const manifestSeed = `${result.uploadedFiles}:${result.uploadedBytes}:${result.typeDirs.join(',')}`;
				const digest = await computeSha256(manifestSeed);
				const destFolders = formatMediaTypeFolders(result.typeDirs);
				const summary = `${result.uploadedFiles}/${result.totalFiles} saved (${formatBytes(result.uploadedBytes)}) · ${result.throughputMbS} MB/s -> ${destFolders}`;

				uploaderReceipt = {
					id: `up-${Date.now()}`,
					session: 'uploader',
					target,
					summary,
					digest,
					submittedAt: formatTimestamp()
				};

				if (result.failedFiles > 0) {
					const reason = result.errors[0] ?? 'check server log';
					uploadErrorMsg = `${result.failedFiles} file(s) failed: ${reason}`;
					appendLog('WARN', `Rust upload partial: ${result.uploadedFiles}/${result.totalFiles} saved, ${result.failedFiles} failed`);
					notify(
						'warning',
						'UPLOAD PARTIAL',
						`Saved ${result.uploadedFiles}/${result.totalFiles} file(s) (${destFolders}), ${result.failedFiles} failed.`,
						5500
					);
				} else {
					appendLog('SUBMIT', `[RUST MEDIA UPLOADED] ${summary}`);
					notify(
						'success',
						'UPLOAD TO MEDIA COMPLETE',
						`Saved ${result.uploadedFiles} file(s) (${formatBytes(result.uploadedBytes)}) -> ${destFolders} at ${result.throughputMbS} MB/s.`,
						5200
					);
				}
			}

			await refreshRustHealth(false);
		} catch (err) {
			uploaderReceipt = null;
			if (err instanceof DOMException && err.name === 'AbortError') {
				uploadErrorMsg = 'Upload cancelled by user.';
				appendLog('WARN', 'Rust multipart upload cancelled by user');
				notify('warning', 'UPLOAD CANCELLED', 'Multipart upload stopped by user.');
			} else {
				const msg = err instanceof Error ? err.message : 'Unable to reach Rust /api/upload';
				uploadErrorMsg = `Rust upload error: ${msg}. Ensure backend server is running on port 8080.`;
				appendLog('WARN', `Rust upload error: ${msg}`);
				notify('error', 'UPLOAD FAILED', uploadErrorMsg, 6000);
			}
		} finally {
			isUploadingToRust = false;
			uploadAbortController = null;
		}
	}

	function handleCancelUpload() {
		uploadAbortController?.abort();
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
		notify('info', 'LOG CLEARED', 'Terminal event stream cleared.', 2400);
	}
</script>

<svelte:head>
	<title>JUTAK // Attack Console (/attack)</title>
</svelte:head>

<div class="attack-page">
	<!-- Top Command Header + Dual-Session Switch Bar -->
	<section class="cyber-panel command-banner" aria-label="Attack route command and session switcher">
		<div class="command-top">
			<div class="prompt-block">
				<div class="cli-line mono">
					<span class="cli-user">root@jutak</span><span class="cli-sep">:</span><span class="cli-route">~/routes/attack</span><span class="cli-dollar">$</span>
					<span class="cli-cmd">
						{#if activeSession === 'editor'}
							attack-console --session=text-editor --uploader=off
						{:else}
							attack-console --session=file-uploader --text-editor=off
						{/if}
					</span>
					<span class="terminal-cursor" aria-hidden="true"></span>
				</div>
				<h1 class="page-title">Attack Data Console</h1>
				<p class="page-subtitle">
					Switch between <strong>Text Editor</strong> and <strong>File Uploader</strong> sessions. Strictly accepts <strong>CSV (.csv)</strong> and <strong>JSON (.json)</strong> datasets saved into <code>media/csv</code> &amp; <code>media/json</code>.
				</p>
			</div>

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
		</div>

		<!-- Dedicated Switch Button Bar separating Text Editor & File Uploader -->
		<div class="switch-bar">
			<div class="switch-cluster" role="group" aria-label="Attack input session switch">
				<button
					type="button"
					class="session-opt mono"
					class:session-opt-active={activeSession === 'uploader'}
					aria-pressed={activeSession === 'uploader'}
					onclick={() => setSession('uploader')}
				>
					<CyberIcon name="upload" size={14} />
					<span>FILE UPLOADER</span>
				</button>

				<button
					type="button"
					role="switch"
					aria-checked={activeSession === 'editor'}
					aria-label="Toggle between File Uploader and Text Editor session"
					class="cyber-switch"
					class:switch-editor={activeSession === 'editor'}
					onclick={toggleSessionSwitch}
					title="Switch active session"
				>
					<span class="switch-thumb"></span>
				</button>

				<button
					type="button"
					class="session-opt mono"
					class:session-opt-active={activeSession === 'editor'}
					aria-pressed={activeSession === 'editor'}
					onclick={() => setSession('editor')}
				>
					<CyberIcon name="code" size={14} />
					<span>TEXT EDITOR</span>
				</button>
			</div>

			<div class="session-status-badges mono">
				<span class="cyber-badge" class:cyber-badge-cyan={activeSession === 'editor'}>
					TEXT EDITOR: {activeSession === 'editor' ? 'ON' : 'OFF'}
				</span>
				<span class="cyber-badge" class:cyber-badge-cyan={activeSession === 'uploader'}>
					FILE UPLOADER: {activeSession === 'uploader' ? 'ON' : 'OFF'}
				</span>
			</div>
		</div>
	</section>

	<!-- Active Session Workspace + Session-Scoped Analyzer & Submit -->
	<div class="session-workspace">
		<div class="primary-pane">
			{#if activeSession === 'editor'}
				<UniversalHtmlEditor
					bind:value={editorContent}
					bind:formatSelector={editorFormatSelector}
					theme={themeCtx?.current ?? 'dark'}
					onLog={appendLog}
				/>
			{:else}
				<FileDropzone
					files={attachedFiles}
					{selectedFileId}
					onAddFiles={handleAddFiles}
					onRemoveFile={handleRemoveFile}
					onRemoveFiles={handleRemoveFiles}
					onClearFiles={handleClearFiles}
					onSelectFile={(id) => (selectedFileId = id)}
				/>

				<FilePreviewStage
					files={attachedFiles}
					{selectedFileId}
					theme={themeCtx?.current ?? 'dark'}
					onSelectFile={(id) => (selectedFileId = id)}
					onEnsurePrepared={ensureFilesPrepared}
				/>
			{/if}
		</div>

		<!-- Session-Scoped Analyzer & Dedicated Per-Session Submit Panel -->
		<aside class="inspector-rail" aria-label="Active session analyzer and submit controls">
			{#if activeSession === 'editor'}
				<!-- SESSION A: TEXT EDITOR ANALYZER & SUBMIT -->
				<section class="cyber-panel analyzer-panel" aria-labelledby="editor-analyzer-heading">
					<header class="cyber-panel-header">
						<div class="terminal-label" id="editor-analyzer-heading">
							<CyberIcon name="shield" size={15} />
							<span>ANALYZER // TEXT_EDITOR</span>
						</div>
						<span class="cyber-badge cyber-badge-cyan">{editorFormatInfo.label}</span>
					</header>

					<div class="analyzer-body">
						<div class="session-source-banner mono">
							<span>MODE: <strong>TEXT EDITOR ACTIVE</strong></span>
							<span class="off-pill">UPLOADER: OFF</span>
						</div>

						<div class="rust-status-bar mono">
							<span>
								RUST ENGINE:
								<strong class:rust-on={Boolean(rustHealth?.ok)} class:rust-off={!rustHealth?.ok}>
									{rustHealth?.ok ? `ONLINE (${rustHealth.max_concurrent_io} IO)` : 'OFFLINE'}
								</strong>
							</span>
							<button
								type="button"
								class="link-reset mono"
								onclick={() => refreshRustHealth(true)}
								title={rustHealth?.media_dir || 'Check Rust backend /api/health'}
							>
								PING
							</button>
						</div>

						<div class="stat-grid">
							<div class="stat-tile">
								<span class="stat-label mono">FORMAT STATUS</span>
								<span class="stat-val mono">{editorDataAnalysis.formatLabel}</span>
							</div>
							<div class="stat-tile">
								<span class="stat-label mono">RECORDS / ROWS</span>
								<span class="stat-val mono">{editorDataAnalysis.recordCount}</span>
							</div>
							<div class="stat-tile">
								<span class="stat-label mono">FIELDS / COLS</span>
								<span class="stat-val mono">{editorDataAnalysis.fieldCount}</span>
							</div>
							<div class="stat-tile">
								<span class="stat-label mono">BUFFER SIZE</span>
								<span class="stat-val mono">{formatBytes(editorByteSize)} ({editorLineCount}L)</span>
							</div>
						</div>

						<div class="digest-box">
							<span class="digest-label mono">TEXT EDITOR SHA-256 DIGEST</span>
							<code class="digest-value mono" title={editorSha256}>{editorSha256}</code>
						</div>

						{#if editorDataAnalysis.fields.length > 0}
							<div class="tag-cloud">
								<span class="digest-label mono">DETECTED FIELDS / HEADERS</span>
								<div class="tag-list">
									{#each editorDataAnalysis.fields as field (field)}
										<span class="tag-pill mono">{field}</span>
									{/each}
								</div>
							</div>
						{/if}

						<!-- Dedicated Submit Section for Text Editor ONLY -->
						<div class="submit-box">
							<div class="submit-head mono">
								<span>TEXT EDITOR SUBMIT</span>
								<span>{editorContent.trim() ? 'READY' : 'EMPTY'}</span>
							</div>
							<button
								id="submit-text-editor"
								type="button"
								class="cyber-btn cyber-btn-primary submit-btn"
								disabled={!editorContent.trim() || isSubmittingEditor}
								onclick={handleSubmitTextEditor}
							>
								<CyberIcon name="send" size={15} />
								<span>{isSubmittingEditor ? 'UPLOADING TO MEDIA...' : 'SUBMIT TEXT EDITOR'}</span>
							</button>
							<button
								type="button"
								class="cyber-btn cyber-btn-danger reset-btn"
								disabled={(!editorContent && !editorReceipt && !editorErrorMsg) || isSubmittingEditor}
								onclick={handleResetEditorSession}
							>
								<CyberIcon name="trash" size={14} />
								<span>RESET TEXT EDITOR</span>
							</button>
						</div>

						{#if editorErrorMsg}
							<div class="error-card mono" role="alert">
								{editorErrorMsg}
							</div>
						{/if}

						{#if editorReceipt}
							<div class="receipt-card mono" role="status">
								<div class="receipt-title">
									<CyberIcon name="check" size={14} />
									<span>TEXT EDITOR SUBMITTED</span>
									<span class="receipt-time">{editorReceipt.submittedAt}</span>
								</div>
								<div class="receipt-line">TARGET: {editorReceipt.target}</div>
								<div class="receipt-line">{editorReceipt.summary}</div>
								<div class="receipt-hash">SHA256: {editorReceipt.digest.slice(0, 24)}...</div>
							</div>
						{/if}
					</div>
				</section>
			{:else}
				<!-- SESSION B: FILE UPLOADER ANALYZER & SUBMIT -->
				<section class="cyber-panel analyzer-panel" aria-labelledby="uploader-analyzer-heading">
					<header class="cyber-panel-header">
						<div class="terminal-label" id="uploader-analyzer-heading">
							<CyberIcon name="shield" size={15} />
							<span>ANALYZER // FILE_UPLOADER</span>
						</div>
						<span class="cyber-badge cyber-badge-cyan">
							{inspectedFile
								? inspectedFile.extension
								: `${uploaderStats.fileCount} ${uploaderStats.fileCount === 1 ? 'FILE' : 'FILES'}`}
						</span>
					</header>

					<div class="analyzer-body">
						<div class="session-source-banner mono">
							<span>MODE: <strong>FILE UPLOADER ACTIVE</strong></span>
							<span class="off-pill">EDITOR: OFF</span>
						</div>

						<div class="rust-status-bar mono">
							<span>
								RUST ENGINE:
								<strong class:rust-on={Boolean(rustHealth?.ok)} class:rust-off={!rustHealth?.ok}>
									{rustHealth?.ok ? `ONLINE (${rustHealth.max_concurrent_io} IO)` : 'OFFLINE'}
								</strong>
							</span>
							<button
								type="button"
								class="link-reset mono"
								onclick={() => refreshRustHealth(true)}
								title={rustHealth?.media_dir || 'Check Rust backend /api/health'}
							>
								PING
							</button>
						</div>

						{#if inspectedFile}
							<div class="inspect-banner mono">
								<span>INSPECTING: {inspectedFile.name}</span>
								<button
									type="button"
									class="link-reset mono"
									onclick={() => (selectedFileId = null)}
								>
									SHOW ALL
								</button>
							</div>

							<div class="stat-grid">
								<div class="stat-tile">
									<span class="stat-label mono">FILE FORMAT</span>
									<span class="stat-val mono">{inspectedFile.analysis.formatLabel}</span>
								</div>
								<div class="stat-tile">
									<span class="stat-label mono">FILE SIZE</span>
									<span class="stat-val mono">{formatBytes(inspectedFile.size)}</span>
								</div>
								<div class="stat-tile">
									<span class="stat-label mono">RECORDS / ROWS</span>
									<span class="stat-val mono">{inspectedFile.analysis.recordCount}</span>
								</div>
								<div class="stat-tile">
									<span class="stat-label mono">FIELDS / COLS</span>
									<span class="stat-val mono">{inspectedFile.analysis.fieldCount}</span>
								</div>
							</div>

							<div class="digest-box">
								<span class="digest-label mono">FILE SHA-256 DIGEST</span>
								<code class="digest-value mono" title={inspectedFile.sha256}>
									{inspectedFile.sha256 || 'unavailable'}
								</code>
							</div>

							{#if inspectedFile.analysis.fields.length > 0}
								<div class="tag-cloud">
									<span class="digest-label mono">DETECTED FIELDS / HEADERS</span>
									<div class="tag-list">
										{#each inspectedFile.analysis.fields as field (field)}
											<span class="tag-pill mono">{field}</span>
										{/each}
									</div>
								</div>
							{/if}
						{:else}
							<div class="stat-grid">
								<div class="stat-tile">
									<span class="stat-label mono">TOTAL FILES</span>
									<span class="stat-val mono">{uploaderStats.fileCount}</span>
								</div>
								<div class="stat-tile">
									<span class="stat-label mono">TOTAL PAYLOAD</span>
									<span class="stat-val mono">{formatBytes(uploaderStats.totalBytes)}</span>
								</div>
								<div class="stat-tile">
									<span class="stat-label mono">JSON / CSV FILES</span>
									<span class="stat-val mono">
										{uploaderStats.jsonFileCount} / {uploaderStats.csvFileCount}
									</span>
								</div>
								<div class="stat-tile">
									<span class="stat-label mono">PARSED RECORDS</span>
									<span class="stat-val mono">{uploaderStats.totalRecords}</span>
								</div>
							</div>

							<div class="digest-box">
								<span class="digest-label mono">UPLOADER MANIFEST SHA-256</span>
								<code class="digest-value mono" title={uploaderManifestSha256}>
									{uploaderManifestSha256}
								</code>
							</div>

							{#if uploaderStats.extensions.length > 0}
								<div class="tag-cloud">
									<span class="digest-label mono">ALLOWED QUEUED TYPES</span>
									<div class="tag-list">
										{#each uploaderStats.extensions as ext (ext)}
											<span class="tag-pill mono">.{ext.toLowerCase()}</span>
										{/each}
									</div>
								</div>
							{/if}

							{#if uploaderStats.uniqueFields.length > 0}
								<div class="tag-cloud">
									<span class="digest-label mono">FIELDS ACROSS FILES</span>
									<div class="tag-list">
										{#each uploaderStats.uniqueFields as field (field)}
											<span class="tag-pill mono">{field}</span>
										{/each}
									</div>
								</div>
							{/if}
						{/if}

						<!-- Dedicated Submit Section for File Uploader ONLY -->
						<div class="submit-box">
							<div class="submit-head mono">
								<span>RUST MEDIA UPLOAD</span>
								<span>{attachedFiles.length > 0 ? `${attachedFiles.length} READY` : 'NO FILES'}</span>
							</div>
							<button
								id="submit-file-uploader"
								type="button"
								class="cyber-btn cyber-btn-primary submit-btn"
								disabled={attachedFiles.length === 0 || isUploadingToRust}
								onclick={handleSubmitFileUploader}
							>
								<CyberIcon name="upload" size={15} />
								<span>
									{isUploadingToRust
										? `UPLOADING (${uploadProgress?.uploadedFiles ?? 0}/${attachedFiles.length})...`
										: 'SUBMIT FILE UPLOADER'}
								</span>
							</button>
							{#if isUploadingToRust}
								<button
									type="button"
									class="cyber-btn cyber-btn-danger reset-btn"
									onclick={handleCancelUpload}
								>
									<span>CANCEL UPLOAD</span>
								</button>
							{/if}
							<button
								type="button"
								class="cyber-btn cyber-btn-danger reset-btn"
								disabled={(attachedFiles.length === 0 && !uploaderReceipt) || isUploadingToRust}
								onclick={handleClearFiles}
							>
								<CyberIcon name="trash" size={14} />
								<span>RESET FILE UPLOADER</span>
							</button>
						</div>

						{#if uploadProgress && (isUploadingToRust || uploadProgress.completedBatches > 0)}
							{@const savedPct =
								uploadProgress.totalFiles > 0
									? Math.round((uploadProgress.uploadedFiles / uploadProgress.totalFiles) * 100)
									: 0}
							{@const allFailed =
								!isUploadingToRust &&
								uploadProgress.uploadedFiles === 0 &&
								uploadProgress.failedFiles > 0}
							{@const hasPartialFail = uploadProgress.failedFiles > 0 && uploadProgress.uploadedFiles > 0}
							<div class="upload-progress-box mono">
								<div class="progress-meta">
									<span>{uploadProgress.uploadedFiles} / {uploadProgress.totalFiles} FILES</span>
									<span>
										{#if uploadProgress.failedFiles > 0}
											{savedPct}% · {uploadProgress.failedFiles} FAILED
										{:else}
											{savedPct}% · {uploadProgress.throughputMbS} MB/s
										{/if}
									</span>
								</div>
								<div class="progress-track">
									<div
										class="progress-fill"
										class:progress-fill-error={allFailed}
										class:progress-fill-warn={hasPartialFail}
										style={`width: ${allFailed ? 100 : savedPct}%`}
									></div>
								</div>
							</div>
						{/if}

						{#if uploadErrorMsg}
							<div class="error-card mono" role="alert">
								{uploadErrorMsg}
							</div>
						{/if}

						{#if uploaderReceipt}
							<div class="receipt-card mono" role="status">
								<div class="receipt-title">
									<CyberIcon name="check" size={14} />
									<span>FILE UPLOADER SUBMITTED</span>
									<span class="receipt-time">{uploaderReceipt.submittedAt}</span>
								</div>
								<div class="receipt-line">TARGET: {uploaderReceipt.target}</div>
								<div class="receipt-line">{uploaderReceipt.summary}</div>
								<div class="receipt-hash">MANIFEST: {uploaderReceipt.digest.slice(0, 24)}...</div>
							</div>
						{/if}
					</div>
				</section>
			{/if}
		</aside>
	</div>

	<!-- Terminal Event Log Stream -->
	<section class="cyber-panel log-panel" aria-labelledby="log-heading">
		<header class="cyber-panel-header">
			<div class="terminal-label" id="log-heading">
				<CyberIcon name="terminal" size={15} />
				<span>03 // TERMINAL_EVENT_LOG</span>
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
						class:lvl-submit={entry.level === 'SUBMIT'}
						class:lvl-session={entry.level === 'SESSION'}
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
		align-items: flex-end;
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
		font-size: clamp(1.38rem, 2.5vw, 1.92rem);
		font-weight: 700;
		letter-spacing: 0.03em;
		text-transform: uppercase;
		color: var(--text-heading);
	}

	.page-subtitle {
		margin: 0;
		font-size: 0.89rem;
		color: var(--text-secondary);
		max-width: 68ch;
	}

	.session-field {
		display: flex;
		flex-direction: column;
		gap: 0.28rem;
		min-width: 240px;
		flex: 0 1 280px;
	}

	.field-label {
		font-size: 0.66rem;
		letter-spacing: 0.08em;
		color: var(--text-muted);
	}

	/* Session Switch Bar */
	.switch-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.75rem;
		padding-top: 0.85rem;
		border-top: 1px solid var(--border-subtle);
	}

	.switch-cluster {
		display: inline-flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.55rem;
		padding: 0.35rem 0.5rem;
		border-radius: var(--radius-md);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-dim);
	}

	.session-opt {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		padding: 0.42rem 0.78rem;
		border-radius: var(--radius-sm);
		border: 1px solid transparent;
		background: transparent;
		color: var(--text-muted);
		font-size: 0.74rem;
		font-weight: 700;
		letter-spacing: 0.05em;
		cursor: pointer;
		transition: all 140ms ease;
	}

	.session-opt:hover {
		color: var(--text-primary);
		background: var(--bg-hover);
	}

	.session-opt-active {
		color: #ffffff;
		background: linear-gradient(135deg, #0284c7, #2563eb);
		border-color: rgba(56, 189, 248, 0.8);
		box-shadow: var(--shadow-glow);
	}

	.cyber-switch {
		position: relative;
		width: 52px;
		height: 28px;
		padding: 3px;
		border-radius: 999px;
		border: 1px solid var(--border-mid);
		background: var(--bg-input);
		cursor: pointer;
		transition: border-color 150ms ease, box-shadow 150ms ease;
		flex-shrink: 0;
	}

	.cyber-switch:hover {
		border-color: var(--cyber-cyan);
		box-shadow: var(--shadow-glow);
	}

	.switch-thumb {
		display: block;
		width: 20px;
		height: 20px;
		border-radius: 999px;
		background: linear-gradient(135deg, #38bdf8, #2563eb);
		box-shadow: 0 0 10px rgba(0, 229, 255, 0.5);
		transition: transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
		transform: translateX(0);
	}

	.cyber-switch.switch-editor .switch-thumb {
		transform: translateX(24px);
		background: linear-gradient(135deg, #00e5ff, #0284c7);
	}

	.session-status-badges {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.45rem;
	}

	/* Main Workspace Grid: Active Input Left, Analyzer + Submit Right */
	.session-workspace {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(320px, 390px);
		gap: 1.05rem;
		align-items: start;
	}

	.primary-pane,
	.inspector-rail {
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 1.05rem;
	}

	.analyzer-body {
		padding: 0.95rem 1rem;
		display: flex;
		flex-direction: column;
		gap: 0.85rem;
	}

	.session-source-banner {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
		padding: 0.5rem 0.7rem;
		border-radius: var(--radius-sm);
		background: var(--badge-cyan-bg);
		border: 1px solid var(--badge-cyan-border);
		font-size: 0.69rem;
		color: var(--badge-cyan-text);
	}

	.off-pill {
		color: var(--text-muted);
		font-weight: 600;
	}

	.rust-status-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
		padding: 0.45rem 0.68rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-dim);
		font-size: 0.69rem;
		color: var(--text-secondary);
	}

	.rust-on {
		color: var(--status-ok);
	}

	.rust-off {
		color: var(--status-warn);
	}

	.upload-progress-box {
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
		padding: 0.58rem 0.72rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-mid);
		font-size: 0.68rem;
		color: var(--text-secondary);
	}

	.progress-meta {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
	}

	.progress-track {
		width: 100%;
		height: 7px;
		border-radius: 999px;
		background: var(--bg-input);
		overflow: hidden;
		border: 1px solid var(--border-subtle);
	}

	.progress-fill {
		height: 100%;
		background: linear-gradient(90deg, #0284c7, #00e5ff);
		transition: width 120ms ease;
	}

	.progress-fill.progress-fill-warn {
		background: linear-gradient(90deg, #d97706, #fbbf24);
	}

	.progress-fill.progress-fill-error {
		background: linear-gradient(90deg, #b91c1c, #ef4444);
	}

	.error-card {
		padding: 0.58rem 0.72rem;
		border-radius: var(--radius-sm);
		background: var(--btn-danger-bg);
		border: 1px solid var(--btn-danger-border);
		color: var(--btn-danger-text);
		font-size: 0.7rem;
		word-break: break-word;
	}

	.inspect-banner {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
		padding: 0.45rem 0.68rem;
		border-radius: var(--radius-sm);
		background: var(--badge-bg);
		border: 1px solid var(--badge-border);
		font-size: 0.7rem;
		color: var(--badge-text);
	}

	.inspect-banner span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.link-reset {
		background: transparent;
		border: none;
		color: var(--cyber-cyan);
		font-size: 0.68rem;
		font-weight: 700;
		text-decoration: underline;
		cursor: pointer;
		flex-shrink: 0;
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
		font-size: 0.94rem;
		font-weight: 700;
		color: var(--cyber-cyan);
		word-break: break-word;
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

	/* Per-Session Submit Box */
	.submit-box {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		padding-top: 0.75rem;
		border-top: 1px solid var(--border-subtle);
	}

	.submit-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		font-size: 0.68rem;
		letter-spacing: 0.06em;
		color: var(--text-muted);
	}

	.submit-btn {
		width: 100%;
		padding: 0.66rem 1rem;
		font-size: 0.8rem;
	}

	.reset-btn {
		width: 100%;
		padding: 0.48rem 0.85rem;
		font-size: 0.74rem;
	}

	.receipt-card {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
		padding: 0.68rem 0.78rem;
		border-radius: var(--radius-sm);
		background: var(--badge-cyan-bg);
		border: 1px solid var(--cyber-cyan);
		font-size: 0.7rem;
		color: var(--text-primary);
	}

	.receipt-title {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		font-weight: 700;
		color: var(--cyber-cyan);
	}

	.receipt-time {
		margin-left: auto;
		color: var(--text-muted);
		font-weight: 500;
	}

	.receipt-line {
		color: var(--text-secondary);
		word-break: break-word;
	}

	.receipt-hash {
		color: var(--text-muted);
		word-break: break-all;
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

	.log-level.lvl-session {
		color: var(--cyber-cyan);
	}

	.log-level.lvl-submit {
		color: var(--status-ok);
	}

	.log-level.lvl-warn {
		color: var(--status-warn);
	}

	.log-msg {
		color: var(--text-primary);
		word-break: break-word;
	}

	@media (max-width: 1120px) {
		.session-workspace {
			grid-template-columns: 1fr;
		}
	}

	@media (max-width: 720px) {
		.session-field {
			flex: 1 1 100%;
			min-width: 0;
		}
		.switch-cluster {
			width: 100%;
			justify-content: space-between;
		}
		.session-opt {
			flex: 1 1 auto;
			justify-content: center;
			padding: 0.4rem 0.45rem;
			font-size: 0.69rem;
		}
	}

	@media (max-width: 640px) {
		.command-banner {
			padding: 0.9rem;
		}
		.analyzer-body {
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
		.session-opt span {
			font-size: 0.64rem;
		}
	}
</style>
