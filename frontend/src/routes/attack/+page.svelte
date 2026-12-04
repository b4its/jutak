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
	let showLogs = $state(true);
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
					'Backend server is unreachable on /api/health.'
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
			'Rust backend server is OFFLINE. Start the backend service (make up or cargo run) then click PING.';
		if (mode === 'editor') {
			editorReceipt = null;
			editorErrorMsg = offlineMsg;
		} else {
			uploaderReceipt = null;
			uploadProgress = null;
			uploadErrorMsg = offlineMsg;
		}
		appendLog('WARN', 'Upload aborted: Rust backend engine is OFFLINE');
		notify(
			'error',
			'RUST ENGINE OFFLINE',
			'Cannot upload: Rust backend is unreachable.',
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
			savedPaths: [],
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
				const reason = result.errors[0] ?? 'Rust backend server is unreachable';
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
				const manifestSeed = `${result.uploadedFiles}:${result.uploadedBytes}:${result.typeDirs.join(',')}:${result.savedPaths.join(',')}`;
				const digest = await computeSha256(manifestSeed);
				const destFolders = formatMediaTypeFolders(result.typeDirs);
				const sampleNames =
					result.savedPaths.length > 0
						? ` · ${result.savedPaths
								.slice(0, 2)
								.map((p) => `media/${p}`)
								.join(', ')}${result.uploadedFiles > 2 ? ` (+${result.uploadedFiles - 2} hashed)` : ''}`
						: '';
				const summary = `${result.uploadedFiles}/${result.totalFiles} saved (${formatBytes(result.uploadedBytes)}) · ${result.throughputMbS} MB/s -> ${destFolders}${sampleNames}`;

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
						`Saved ${result.uploadedFiles}/${result.totalFiles} hashed file(s) -> ${destFolders}, ${result.failedFiles} failed.`,
						5500
					);
				} else {
					appendLog('SUBMIT', `[RUST MEDIA UPLOADED] ${summary}`);
					notify(
						'success',
						'UPLOAD TO MEDIA COMPLETE',
						`Saved ${result.uploadedFiles} file(s) with hashed names (${formatBytes(result.uploadedBytes)}) -> ${destFolders}${sampleNames} at ${result.throughputMbS} MB/s.`,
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
				uploadErrorMsg = `Rust upload error: ${msg}. Ensure backend service is running.`;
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
	<!-- Compact Studio Control Header + Session Switcher -->
	<section class="cyber-panel studio-bar" aria-label="Attack data console and session switcher">
		<div class="studio-title-group">
			<div class="studio-title-row">
				<h1 class="page-title display-font">Attack Data Console</h1>
				<div class="format-pair">
					<span class="cyber-badge cyber-badge-csv">CSV</span>
					<span class="cyber-badge cyber-badge-json">JSON</span>
				</div>
			</div>
			<p class="page-subtitle">
				Create or upload datasets stored into <code>media/csv/</code> &amp; <code>media/json/</code>.
			</p>
		</div>

		<div class="switch-cluster" role="group" aria-label="Attack input session switch">
			<button
				type="button"
				class="session-opt"
				class:session-opt-active={activeSession === 'uploader'}
				aria-pressed={activeSession === 'uploader'}
				onclick={() => setSession('uploader')}
			>
				<CyberIcon name="upload" size={14} />
				<span>File Uploader</span>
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
				class="session-opt"
				class:session-opt-active={activeSession === 'editor'}
				aria-pressed={activeSession === 'editor'}
				onclick={() => setSession('editor')}
			>
				<CyberIcon name="code" size={14} />
				<span>Text Editor</span>
			</button>
		</div>

		<div class="session-field">
			<label for="session-tag" class="field-label">Session Tag</label>
			<input
				id="session-tag"
				type="text"
				class="cyber-input tag-input mono"
				bind:value={targetLabel}
				placeholder="e.g. session-alpha-01"
			/>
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
			{#snippet engineBadge()}
				<div class="engine-pill-row">
					<span
						class="engine-pill mono"
						class:engine-on={Boolean(rustHealth?.ok)}
						class:engine-off={!rustHealth?.ok}
					>
						<span class="engine-dot" aria-hidden="true"></span>
						<span>
							{rustHealth?.ok ? `Rust · ${rustHealth.max_concurrent_io} IO` : 'Engine Offline'}
						</span>
					</span>
					<button
						type="button"
						class="ping-btn"
						onclick={() => refreshRustHealth(true)}
						title={rustHealth?.media_dir || 'Check Rust backend /api/health'}
						aria-label="Ping Rust engine"
					>
						<CyberIcon name="refresh" size={13} />
						<span>Ping</span>
					</button>
				</div>
			{/snippet}

			{#if activeSession === 'editor'}
				<!-- SESSION A: TEXT EDITOR INSPECTOR & SUBMIT -->
				<section class="cyber-panel analyzer-panel" aria-labelledby="editor-analyzer-heading">
					<header class="cyber-panel-header">
						<div class="terminal-label" id="editor-analyzer-heading">
							<CyberIcon name="shield" size={16} />
							<span>Editor Inspector</span>
						</div>
						{@render engineBadge()}
					</header>

					<div class="analyzer-body">
						<div class="stat-grid">
							<div class="stat-tile">
								<span class="stat-label">Format Status</span>
								<span
									class="stat-val display-font"
									class:stat-ok={editorDataAnalysis.valid}
									class:stat-err={!editorDataAnalysis.valid}
								>
									{editorDataAnalysis.formatLabel}
								</span>
							</div>
							<div class="stat-tile">
								<span class="stat-label">Records / Rows</span>
								<span class="stat-val display-font">{editorDataAnalysis.recordCount}</span>
							</div>
							<div class="stat-tile">
								<span class="stat-label">Fields / Cols</span>
								<span class="stat-val display-font">{editorDataAnalysis.fieldCount}</span>
							</div>
							<div class="stat-tile">
								<span class="stat-label">Payload Size</span>
								<span class="stat-val display-font">{formatBytes(editorByteSize)}</span>
							</div>
						</div>

						<div class="digest-box">
							<div class="digest-head">
								<span class="digest-label">Destination Path</span>
								<span class="digest-dest mono">
									media/{editorFormatInfo.ext}/&lt;sha256(ts:{editorFormatInfo.ext})&gt;.{editorFormatInfo.ext}
								</span>
							</div>
							<div class="digest-hash mono" title={editorSha256}>SHA-256: {editorSha256}</div>
						</div>

						{#if editorDataAnalysis.fields.length > 0}
							<div class="tag-cloud">
								<span class="digest-label">Detected Fields</span>
								<div class="tag-list">
									{#each editorDataAnalysis.fields as field (field)}
										<span class="tag-pill mono">{field}</span>
									{/each}
								</div>
							</div>
						{/if}

						<div class="submit-box">
							<button
								id="submit-text-editor"
								type="button"
								class="cyber-btn cyber-btn-primary submit-btn"
								disabled={!editorContent.trim() || isSubmittingEditor}
								onclick={handleSubmitTextEditor}
							>
								<CyberIcon name="send" size={15} />
								<span>
									{isSubmittingEditor
										? 'Saving to media/...'
										: `Save ${editorFormatInfo.ext.toUpperCase()} -> media/${editorFormatInfo.ext}/`}
								</span>
							</button>
							<button
								type="button"
								class="cyber-btn cyber-btn-ghost reset-btn"
								disabled={(!editorContent && !editorReceipt && !editorErrorMsg) || isSubmittingEditor}
								onclick={handleResetEditorSession}
							>
								<CyberIcon name="trash" size={14} />
								<span>Reset Buffer</span>
							</button>
						</div>

						{#if editorErrorMsg}
							<div class="error-card" role="alert">
								{editorErrorMsg}
							</div>
						{/if}

						{#if editorReceipt}
							<div class="receipt-card" role="status">
								<div class="receipt-title">
									<CyberIcon name="check" size={14} />
									<span>Saved to Media</span>
									<span class="receipt-time mono">{editorReceipt.submittedAt}</span>
								</div>
								<div class="receipt-line mono">{editorReceipt.summary}</div>
								<div class="receipt-hash mono">SHA-256: {editorReceipt.digest.slice(0, 24)}...</div>
							</div>
						{/if}
					</div>
				</section>
			{:else}
				<!-- SESSION B: FILE UPLOADER INSPECTOR & SUBMIT -->
				<section class="cyber-panel analyzer-panel" aria-labelledby="uploader-analyzer-heading">
					<header class="cyber-panel-header">
						<div class="terminal-label" id="uploader-analyzer-heading">
							<CyberIcon name="shield" size={16} />
							<span>Uploader Inspector</span>
						</div>
						{@render engineBadge()}
					</header>

					<div class="analyzer-body">
						{#if inspectedFile}
							<div class="inspect-banner">
								<span class="mono">{inspectedFile.name}</span>
								<button
									type="button"
									class="link-reset"
									onclick={() => (selectedFileId = null)}
								>
									Show Summary
								</button>
							</div>

							<div class="stat-grid">
								<div class="stat-tile">
									<span class="stat-label">Format</span>
									<span class="stat-val display-font">{inspectedFile.analysis.formatLabel}</span>
								</div>
								<div class="stat-tile">
									<span class="stat-label">Size</span>
									<span class="stat-val display-font">{formatBytes(inspectedFile.size)}</span>
								</div>
								<div class="stat-tile">
									<span class="stat-label">Records / Rows</span>
									<span class="stat-val display-font">{inspectedFile.analysis.recordCount}</span>
								</div>
								<div class="stat-tile">
									<span class="stat-label">Fields / Cols</span>
									<span class="stat-val display-font">{inspectedFile.analysis.fieldCount}</span>
								</div>
							</div>

							<div class="digest-box">
								<div class="digest-hash mono" title={inspectedFile.sha256}>
									SHA-256: {inspectedFile.sha256 || 'unavailable'}
								</div>
							</div>

							{#if inspectedFile.analysis.fields.length > 0}
								<div class="tag-cloud">
									<span class="digest-label">Detected Fields</span>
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
									<span class="stat-label">Queued Files</span>
									<span class="stat-val display-font">{uploaderStats.fileCount}</span>
								</div>
								<div class="stat-tile">
									<span class="stat-label">Total Size</span>
									<span class="stat-val display-font">{formatBytes(uploaderStats.totalBytes)}</span>
								</div>
								<div class="stat-tile">
									<span class="stat-label">JSON / CSV</span>
									<span class="stat-val display-font">
										{uploaderStats.jsonFileCount} / {uploaderStats.csvFileCount}
									</span>
								</div>
								<div class="stat-tile">
									<span class="stat-label">Parsed Records</span>
									<span class="stat-val display-font">{uploaderStats.totalRecords}</span>
								</div>
							</div>

							<div class="digest-box">
								<div class="digest-head">
									<span class="digest-label">Target Directories</span>
									<span class="digest-dest mono">media/csv/&lt;sha256(ts:csv)&gt;.csv · media/json/&lt;sha256(ts:json)&gt;.json</span>
								</div>
								<div class="digest-hash mono" title={uploaderManifestSha256}>
									Manifest: {uploaderManifestSha256}
								</div>
							</div>

							{#if uploaderStats.uniqueFields.length > 0}
								<div class="tag-cloud">
									<span class="digest-label">Fields Across Datasets</span>
									<div class="tag-list">
										{#each uploaderStats.uniqueFields as field (field)}
											<span class="tag-pill mono">{field}</span>
										{/each}
									</div>
								</div>
							{/if}
						{/if}

						<div class="submit-box">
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
										? `Uploading ${uploadProgress?.uploadedFiles ?? 0}/${attachedFiles.length}...`
										: attachedFiles.length > 0
											? `Upload ${attachedFiles.length} File(s) to media/`
											: 'Upload Files to media/'}
								</span>
							</button>
							{#if isUploadingToRust}
								<button
									type="button"
									class="cyber-btn cyber-btn-danger reset-btn"
									onclick={handleCancelUpload}
								>
									<span>Cancel Upload</span>
								</button>
							{/if}
							<button
								type="button"
								class="cyber-btn cyber-btn-ghost reset-btn"
								disabled={(attachedFiles.length === 0 && !uploaderReceipt) || isUploadingToRust}
								onclick={handleClearFiles}
							>
								<CyberIcon name="trash" size={14} />
								<span>Clear Queue</span>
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
									<span>{uploadProgress.uploadedFiles} / {uploadProgress.totalFiles} Files</span>
									<span>
										{#if uploadProgress.failedFiles > 0}
											{savedPct}% · {uploadProgress.failedFiles} failed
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
							<div class="error-card" role="alert">
								{uploadErrorMsg}
							</div>
						{/if}

						{#if uploaderReceipt}
							<div class="receipt-card" role="status">
								<div class="receipt-title">
									<CyberIcon name="check" size={14} />
									<span>Upload Complete</span>
									<span class="receipt-time mono">{uploaderReceipt.submittedAt}</span>
								</div>
								<div class="receipt-line mono">{uploaderReceipt.summary}</div>
								<div class="receipt-hash mono">Manifest: {uploaderReceipt.digest.slice(0, 24)}...</div>
							</div>
						{/if}
					</div>
				</section>
			{/if}
		</aside>
	</div>

	<!-- Collapsible Activity Log -->
	<section class="cyber-panel log-panel" aria-labelledby="log-heading">
		<header class="cyber-panel-header log-header">
			<div class="terminal-label" id="log-heading">
				<CyberIcon name="terminal" size={15} />
				<span>Activity Log ({logs.length})</span>
			</div>
			<div class="log-actions">
				<button type="button" class="cyber-btn cyber-btn-ghost btn-clear-log" onclick={() => (showLogs = !showLogs)}>
					{showLogs ? 'Collapse' : 'Expand'}
				</button>
				<button type="button" class="cyber-btn cyber-btn-ghost btn-clear-log" onclick={clearLogs}>
					Clear
				</button>
			</div>
		</header>

		{#if showLogs}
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
							{entry.level}
						</span>
						<span class="log-msg">{entry.message}</span>
					</div>
				{/each}
			</div>
		{/if}
	</section>
</div>

<style>
	.attack-page {
		display: flex;
		flex-direction: column;
		gap: 0.9rem;
	}

	.studio-bar {
		padding: 0.8rem 1.05rem;
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.75rem 1.25rem;
		background: var(--bg-panel-banner);
	}

	.studio-title-group {
		display: flex;
		flex-direction: column;
		gap: 0.18rem;
		min-width: 0;
		flex: 1 1 250px;
	}

	.studio-title-row {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.55rem;
	}

	.format-pair {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
	}

	.page-title {
		margin: 0;
		font-size: clamp(1.3rem, 2.2vw, 1.68rem);
		font-weight: 700;
		letter-spacing: 0.03em;
		text-transform: uppercase;
		color: var(--text-heading);
		line-height: 1.1;
	}

	.page-subtitle {
		margin: 0;
		font-size: 0.82rem;
		color: var(--text-secondary);
	}

	.page-subtitle code {
		font-family: var(--font-mono);
		font-size: 0.76rem;
		color: var(--cyber-sky);
	}

	.switch-cluster {
		display: inline-flex;
		align-items: center;
		gap: 0.45rem;
		padding: 0.28rem 0.38rem;
		border-radius: var(--radius-md);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-dim);
	}

	.session-opt {
		display: inline-flex;
		align-items: center;
		gap: 0.38rem;
		padding: 0.36rem 0.76rem;
		border-radius: var(--radius-sm);
		border: 1px solid transparent;
		background: transparent;
		color: var(--text-secondary);
		font-family: var(--font-sans);
		font-size: 0.78rem;
		font-weight: 600;
		cursor: pointer;
		transition: all 140ms ease;
	}

	.session-opt:hover {
		color: var(--text-heading);
		background: var(--bg-hover);
	}

	.session-opt-active {
		color: #ffffff;
		background: linear-gradient(135deg, #0284c7, #2563eb);
		box-shadow: 0 2px 10px rgba(37, 99, 235, 0.25);
	}

	.cyber-switch {
		position: relative;
		width: 44px;
		height: 24px;
		padding: 3px;
		border-radius: 999px;
		border: 1px solid var(--border-mid);
		background: var(--bg-input);
		cursor: pointer;
		flex-shrink: 0;
	}

	.switch-thumb {
		display: block;
		width: 16px;
		height: 16px;
		border-radius: 999px;
		background: var(--cyber-sky);
		transition: transform 170ms cubic-bezier(0.22, 1, 0.36, 1);
		transform: translateX(0);
	}

	.cyber-switch.switch-editor .switch-thumb {
		transform: translateX(20px);
	}

	.session-field {
		display: flex;
		flex-direction: column;
		gap: 0.2rem;
		min-width: 200px;
		flex: 0 1 235px;
	}

	.field-label {
		font-size: 0.7rem;
		font-weight: 600;
		color: var(--text-muted);
	}

	.tag-input {
		padding: 0.38rem 0.68rem;
		font-size: 0.8rem;
	}

	/* Main Workspace Grid */
	.session-workspace {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(305px, 365px);
		gap: 0.95rem;
		align-items: start;
	}

	.primary-pane,
	.inspector-rail {
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 0.95rem;
	}

	.analyzer-body {
		padding: 0.9rem;
		display: flex;
		flex-direction: column;
		gap: 0.78rem;
	}

	.engine-pill-row {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
	}

	.engine-pill {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		padding: 0.18rem 0.55rem;
		border-radius: 999px;
		font-size: 0.67rem;
		font-weight: 600;
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
	}

	.engine-pill.engine-on {
		border-color: var(--csv-border);
		background: var(--csv-bg);
		color: var(--csv-accent);
	}

	.engine-pill.engine-off {
		border-color: var(--btn-danger-border);
		background: var(--btn-danger-bg);
		color: var(--status-danger);
	}

	.engine-dot {
		width: 6px;
		height: 6px;
		border-radius: 999px;
		background: currentColor;
	}

	.ping-btn {
		display: inline-flex;
		align-items: center;
		gap: 0.28rem;
		padding: 0.2rem 0.5rem;
		border-radius: 999px;
		border: 1px solid var(--border-dim);
		background: var(--btn-bg);
		color: var(--text-secondary);
		font-family: var(--font-sans);
		font-size: 0.7rem;
		font-weight: 600;
		cursor: pointer;
	}

	.ping-btn:hover {
		border-color: var(--cyber-sky);
		color: var(--text-heading);
	}

	.upload-progress-box {
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
		padding: 0.58rem 0.72rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-mid);
		font-size: 0.69rem;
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
		background: var(--border-subtle);
		overflow: hidden;
	}

	.progress-fill {
		height: 100%;
		background: linear-gradient(90deg, #0284c7, #2563eb);
		transition: width 120ms ease;
	}

	.progress-fill.progress-fill-warn {
		background: linear-gradient(90deg, #d97706, #fbbf24);
	}

	.progress-fill.progress-fill-error {
		background: linear-gradient(90deg, #dc2626, #ef4444);
	}

	.error-card {
		padding: 0.62rem 0.76rem;
		border-radius: var(--radius-sm);
		background: var(--btn-danger-bg);
		border: 1px solid var(--btn-danger-border);
		color: var(--status-danger);
		font-size: 0.78rem;
		font-weight: 500;
		word-break: break-word;
	}

	.inspect-banner {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
		padding: 0.45rem 0.68rem;
		border-radius: var(--radius-sm);
		background: var(--json-bg);
		border: 1px solid var(--json-border);
		font-size: 0.74rem;
		color: var(--json-accent);
	}

	.inspect-banner span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.link-reset {
		background: transparent;
		border: none;
		color: var(--cyber-sky);
		font-size: 0.74rem;
		font-weight: 600;
		text-decoration: underline;
		cursor: pointer;
		flex-shrink: 0;
	}

	.stat-grid {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.5rem;
	}

	.stat-tile {
		display: flex;
		flex-direction: column;
		gap: 0.12rem;
		padding: 0.58rem 0.72rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-dim);
	}

	.stat-label {
		font-size: 0.71rem;
		font-weight: 600;
		color: var(--text-muted);
	}

	.stat-val {
		font-size: 1.24rem;
		font-weight: 600;
		line-height: 1.2;
		color: var(--text-heading);
		word-break: break-word;
	}

	.stat-val.stat-ok {
		color: var(--status-ok);
	}

	.stat-val.stat-err {
		color: var(--status-danger);
	}

	.digest-box {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
		padding: 0.58rem 0.72rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-dim);
	}

	.digest-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.45rem;
		flex-wrap: wrap;
	}

	.digest-label {
		font-size: 0.72rem;
		font-weight: 600;
		color: var(--text-secondary);
	}

	.digest-dest {
		font-size: 0.71rem;
		color: var(--cyber-sky);
		word-break: break-all;
	}

	.digest-hash {
		font-size: 0.67rem;
		color: var(--text-muted);
		word-break: break-all;
		line-height: 1.35;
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
		padding: 0.16rem 0.48rem;
		border-radius: 6px;
		font-size: 0.68rem;
		background: var(--badge-cyan-bg);
		border: 1px solid var(--badge-cyan-border);
		color: var(--badge-cyan-text);
	}

	.submit-box {
		display: flex;
		flex-direction: column;
		gap: 0.45rem;
		padding-top: 0.65rem;
		border-top: 1px solid var(--border-subtle);
	}

	.submit-btn {
		width: 100%;
		padding: 0.66rem 1rem;
		font-size: 0.84rem;
	}

	.reset-btn {
		width: 100%;
		padding: 0.45rem 0.8rem;
		font-size: 0.77rem;
	}

	.receipt-card {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
		padding: 0.68rem 0.78rem;
		border-radius: var(--radius-sm);
		background: var(--csv-bg);
		border: 1px solid var(--csv-border);
		color: var(--text-primary);
	}

	.receipt-title {
		display: flex;
		align-items: center;
		gap: 0.38rem;
		font-size: 0.79rem;
		font-weight: 700;
		color: var(--csv-accent);
	}

	.receipt-time {
		margin-left: auto;
		font-size: 0.68rem;
		color: var(--text-muted);
		font-weight: 500;
	}

	.receipt-line {
		font-size: 0.71rem;
		color: var(--text-primary);
		word-break: break-word;
	}

	.receipt-hash {
		font-size: 0.67rem;
		color: var(--text-muted);
		word-break: break-all;
	}

	.log-header {
		padding: 0.55rem 1rem;
	}

	.log-actions {
		display: flex;
		align-items: center;
		gap: 0.35rem;
	}

	.btn-clear-log {
		padding: 0.24rem 0.6rem;
		font-size: 0.72rem;
	}

	.log-stream {
		padding: 0.62rem 1rem;
		max-height: 122px;
		overflow-y: auto;
		display: flex;
		flex-direction: column;
		gap: 0.26rem;
		background: var(--bg-log);
		border-bottom-left-radius: var(--radius-lg);
		border-bottom-right-radius: var(--radius-lg);
		font-size: 0.72rem;
	}

	.log-line {
		display: flex;
		align-items: baseline;
		flex-wrap: wrap;
		gap: 0.45rem;
		line-height: 1.4;
	}

	.log-time {
		color: var(--text-muted);
	}

	.log-level {
		color: var(--cyber-sky);
		font-weight: 700;
	}

	.log-level.lvl-file {
		color: var(--json-accent);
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

	@media (max-width: 760px) {
		.studio-bar {
			padding: 0.75rem 0.9rem;
		}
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
			padding: 0.36rem 0.5rem;
			font-size: 0.74rem;
		}
	}

	@media (max-width: 640px) {
		.analyzer-body {
			padding: 0.8rem;
		}
		.log-stream {
			padding: 0.55rem 0.8rem;
			font-size: 0.69rem;
		}
	}

	@media (max-width: 360px) {
		.stat-grid {
			grid-template-columns: 1fr;
		}
	}
</style>
