<script lang="ts">
	import { afterNavigate, replaceState } from '$app/navigation';
	import { getContext, onDestroy, onMount, tick } from 'svelte';
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import type { ToastLevel } from '#lib/components/CyberToastStack.svelte';
	import FileDropzone from '#lib/components/FileDropzone.svelte';
	import FilePreviewStage from '#lib/components/FilePreviewStage.svelte';
	import LinkAuditPanel from '#lib/components/LinkAuditPanel.svelte';
	import MediaOutputPreview, {
		type MediaPreviewItem
	} from '#lib/components/MediaOutputPreview.svelte';
	import PreviewProgressBar from '#lib/components/PreviewProgressBar.svelte';
	import UniversalHtmlEditor from '#lib/components/UniversalHtmlEditor.svelte';
	import UploadedMergePanel from '#lib/components/UploadedMergePanel.svelte';
	import {
		EDITOR_PRESETS,
		aggregateUploaderAnalysis,
		analyzeCsvJsonContent,
		computeSha256,
		deleteMediaFiles,
		detectContentFormat,
		fetchMediaList,
		fetchRustHealth,
		formatBytes,
		formatTimestamp,
		getFileExtension,
		getMediaDownloadUrl,
		hasNonWhitespace,
		inspectAndPrepareFile,
		isAllowedCsvJsonFile,
		mergeUploadedMedia,
		readLocalFileForPreview,
		renameMediaFile,
		uploadFilesInParallel,
		uploadTextEditorPayload,
		type PreprocessingSessionMode,
		type AttachedFileItem,
		type CanonicalClaimMatch,
		type DroppedFileEntry,
		type EditorAnalysisSnapshot,
		type FormatKind,
		type FormatSelector,
		type MediaEntryInfo,
		type MergeMode,
		type MergeRequest,
		type MergeResponse,
		type MergeScope,
		type ParallelUploadProgress,
		type RustHealthStatus,
		type SessionInventoryInfo,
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

	// Tri-session workspace state: 'editor' | 'uploader' | 'merge'
	let activeSession: PreprocessingSessionMode = $state('editor');

	// Client IP + Incremental Session + Auto-Merge configuration
	let clientIp = $state('127.0.0.1');
	let nextSession = $state('sesi1');
	let mediaSessions: SessionInventoryInfo[] = $state([]);
	let desiredMergeFormat: FormatKind = $state('json');
	let autoMergeEnabled = $state(true);
	let autoMergeDedupByLink = $state(false);
	let autoMergeScope: MergeScope = $state('all');
	let autoMergeOutputName = $state('');

	let asideRenaming = $state(false);
	let asideRenameDraft = $state('');
	let asideRenameBusy = $state(false);
	let asideRenameErr = $state<string | null>(null);
	let asideRenameInputEl: HTMLInputElement | null = $state(null);

	// Session A: Text Editor state (metrics/validation populated off-main-thread by editor Web Worker)
	let editorRef: {
		flush: () => string;
		jumpToLine: (lineNum: number) => void;
		reauditLinks: (column: string, respectRejected: boolean) => Promise<void>;
		checkCandidateLink: (
			candidate: string,
			column: string,
			respectRejected: boolean
		) => Promise<CanonicalClaimMatch>;
		deduplicateByLink: () => Promise<void>;
	} | null = $state(null);
	let linkAuditExpanded = $state(false);
	let linkAuditColumn = $state('auto');
	let linkRespectRejected = $state(false);
	let isDeduplicatingLinks = $state(false);
	let editorContent = $state(EDITOR_PRESETS[0].content);
	let editorFormatSelector: FormatSelector = $state('auto');
	let editorLoadedFilename: string | null = $state(null);
	let editorSnapshot = $state<EditorAnalysisSnapshot>({
		formatInfo: detectContentFormat(EDITOR_PRESETS[0].content, 'auto'),
		analysis: analyzeCsvJsonContent(EDITOR_PRESETS[0].content, 'auto'),
		metrics: { lineCount: 11, wordCount: 22, byteCount: EDITOR_PRESETS[0].content.length, maxLineLength: 40 },
		sha256: 'calculating...',
		isProcessing: false
	});
	let editorReceipt: SessionSubmissionReceipt | null = $state(null);
	let isSubmittingEditor = $state(false);
	let editorErrorMsg: string | null = $state(null);

	// Session B: File Uploader state
	let attachedFiles: AttachedFileItem[] = $state([]);
	let selectedFileId: string | null = $state(null);
	let loadingFileId: string | null = $state(null);
	let uploaderManifestSha256 = $state('no-files-queued');
	let uploaderReceipt: SessionSubmissionReceipt | null = $state(null);
	let rustHealth: RustHealthStatus | null = $state(null);
	let showLogs = $state(true);
	let isUploadingToRust = $state(false);
	let uploadProgress: ParallelUploadProgress | null = $state(null);
	let uploadErrorMsg: string | null = $state(null);
	let uploadAbortController: AbortController | null = null;
	const preparingIds = new Set<string>();

	// Session C: Uploaded Media Vault & Merge Studio state
	let mediaEntries: MediaEntryInfo[] = $state([]);
	let mediaCsvCount = $state(0);
	let mediaJsonCount = $state(0);
	let mediaMergedCount = $state(0);
	let mediaTotalBytes = $state(0);
	let isLoadingMedia = $state(false);
	let latestUploadedPaths: string[] = $state([]);
	let sessionOriginalNames: Record<string, string> = $state({});
	let isMerging = $state(false);
	let lastMergeResult: MergeResponse | null = $state(null);
	let lastMergeSeq = $state(0);
	let inlinePreviewExpanded = $state(true);
	let mergeError: string | null = $state(null);

	let uploadedSourceTotal = $derived(mediaCsvCount + mediaJsonCount);
	let latestCsvCount = $derived(latestUploadedPaths.filter((p) => p.endsWith('.csv')).length);
	let latestJsonCount = $derived(latestUploadedPaths.filter((p) => p.endsWith('.json')).length);

	let lastMergePreviewItem: MediaPreviewItem | null = $derived.by(() => {
		if (!lastMergeResult) return null;
		return {
			relativePath: lastMergeResult.stored_file.relative_path,
			filename: lastMergeResult.stored_file.original_name,
			fileType: lastMergeResult.output_format,
			size: lastMergeResult.stored_file.bytes,
			content: lastMergeResult.preview_text,
			truncated: lastMergeResult.preview_truncated,
			recordCount: lastMergeResult.record_count,
			fieldCount: lastMergeResult.field_count,
			mergedFileCount: lastMergeResult.merged_file_count,
			skippedCount: lastMergeResult.skipped_count,
			skippedFiles: lastMergeResult.skipped_files,
			durationMs: lastMergeResult.duration_ms,
			isMergedOutput: true,
			linkAudit: lastMergeResult.link_audit
		};
	});

	let logs: TerminalLogEntry[] = $state([
		{
			id: 'init-1',
			time: formatTimestamp(),
			level: 'SYS',
			message: 'JUTAK Preprocessing Console mounted on /preprocessing'
		},
		{
			id: 'init-2',
			time: formatTimestamp(),
			level: 'SESSION',
			message: 'Active session: TEXT EDITOR (File Uploader OFF)'
		}
	]);

	// Session-scoped Text Editor derived views (backed by off-thread worker snapshot)
	let editorFormatInfo = $derived(editorSnapshot.formatInfo);
	let editorDataAnalysis = $derived(editorSnapshot.analysis);
	let editorByteSize = $derived(
		editorSnapshot.isProcessing ? editorContent.length : editorSnapshot.metrics.byteCount
	);
	let editorSha256 = $derived(
		editorSnapshot.isProcessing ? 'calculating...' : editorSnapshot.sha256
	);

	// Session-scoped File Uploader derived analysis
	let uploaderStats = $derived(aggregateUploaderAnalysis(attachedFiles));
	let inspectedFile = $derived(
		selectedFileId ? (attachedFiles.find((f) => f.id === selectedFileId) ?? null) : null
	);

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

	async function refreshMediaInventory(silent = true) {
		isLoadingMedia = true;
		try {
			const res = await fetchMediaList({ ip: 'mine', limit: 500 });
			if (res.client_ip) clientIp = res.client_ip;
			if (res.next_session) nextSession = res.next_session;
			mediaSessions = res.sessions ?? [];
			mediaEntries = res.entries;
			mediaCsvCount = res.csv_count ?? 0;
			mediaJsonCount = res.json_count ?? 0;
			mediaMergedCount = res.merged_count ?? 0;
			mediaTotalBytes = res.total_bytes ?? 0;
		} catch (err) {
			if (!silent) {
				const msg = err instanceof Error ? err.message : 'Failed reading media/ directory';
				notify('error', 'MEDIA SYNC FAILED', msg);
			}
		} finally {
			isLoadingMedia = false;
		}
	}

	async function refreshRustHealth(announce = false) {
		rustHealth = await fetchRustHealth();
		if (rustHealth?.ok) {
			void refreshMediaInventory(true);
		}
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

	function syncModeFromUrl(url: URL) {
		const modeParam = url.searchParams.get('mode');
		if (modeParam === 'uploader' || modeParam === 'editor' || modeParam === 'merge') {
			activeSession = modeParam;
		}
	}

	afterNavigate(({ to }) => {
		if (to?.url) {
			syncModeFromUrl(to.url);
		}
	});

	onMount(() => {
		syncModeFromUrl(new URL(window.location.href));

		refreshRustHealth(false);
		const retryTimer = window.setTimeout(() => {
			if (!rustHealth?.ok) refreshRustHealth(false);
		}, 1800);
		const handleFocus = () => {
			if (!rustHealth?.ok) {
				refreshRustHealth(false);
			} else {
				void refreshMediaInventory(true);
			}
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

	function setSession(next: PreprocessingSessionMode) {
		if (next === activeSession) return;
		activeSession = next;
		asideRenaming = false;
		asideRenameErr = null;
		if (typeof window !== 'undefined') {
			const url = new URL(window.location.href);
			url.searchParams.set('mode', next);
			replaceState(url, {});
		}
		if (next === 'editor') {
			appendLog('SESSION', 'Switched to TEXT EDITOR workspace');
		} else if (next === 'uploader') {
			appendLog('SESSION', 'Switched to FILE UPLOADER workspace');
		} else {
			appendLog('SESSION', 'Switched to MERGE & VAULT workspace');
			void refreshMediaInventory(true);
		}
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
								previewTruncated: prepared.previewTruncated,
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
		const totalQueueBytes = attachedFiles.reduce((sum, item) => sum + item.size, 0);
		if (attachedFiles.length <= 50 && totalQueueBytes <= 48 * 1024 * 1024) {
			void ensureFilesPrepared(queuedItems.map((item) => item.id));
		}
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
		editorLoadedFilename = null;
		editorReceipt = null;
		editorErrorMsg = null;
		appendLog('EDITOR', 'Reset Text Editor session buffer');
		notify('warning', 'TEXT EDITOR RESET', 'Cleared Text Editor buffer and receipt.');
	}

	async function handleLoadQueuedFileToEditor(item: AttachedFileItem, mode: 'replace' | 'append') {
		if (loadingFileId) return;
		loadingFileId = item.id;
		try {
			const maxLoadBytes = 16 * 1024 * 1024;
			const { content: text, truncated } = await readLocalFileForPreview(item.file, maxLoadBytes);

			if (mode === 'append' && hasNonWhitespace(editorContent)) {
				editorContent = `${editorContent.trimEnd()}\n${text}`;
				editorLoadedFilename = `${editorLoadedFilename ? `${editorLoadedFilename} + ` : ''}${item.name}`;
			} else {
				editorContent = text;
				editorLoadedFilename = item.name;
				editorFormatSelector = item.extension === 'CSV' ? 'csv' : 'json';
			}

			setSession('editor');
			appendLog('EDITOR', `${mode === 'append' ? 'Appended' : 'Loaded'} "${item.name}" into Text Editor`);
			notify(
				'info',
				mode === 'append' ? 'APPENDED TO EDITOR' : 'LOADED IN EDITOR',
				`${item.name}${truncated ? ' (truncated to 16 MB for editor performance)' : ''}`
			);
		} catch (err) {
			const msg = err instanceof Error ? err.message : 'Unable to read file text';
			notify('error', 'READ FAILED', msg);
		} finally {
			loadingFileId = null;
		}
	}

	function handleLoadContentToEditor(filename: string, content: string, format: 'csv' | 'json') {
		editorContent = content;
		editorLoadedFilename = filename;
		editorFormatSelector = format;
		setSession('editor');
		appendLog('EDITOR', `Opened "${filename}" (${format.toUpperCase()}) in Text Editor`);
		notify('info', 'OPENED IN EDITOR', `Loaded ${filename} into Text Editor.`);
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

	async function runAutoMergeAfterUpload(targetIp: string, sessionName: string) {
		const mode: MergeMode = desiredMergeFormat === 'csv' ? 'all_to_csv' : 'all_to_json';
		await handleRunMerge({
			mode,
			scope: autoMergeScope,
			session: sessionName,
			client_ip: targetIp,
			output_name: autoMergeOutputName.trim() || undefined,
			include_source: false,
			deduplicate: false,
			deduplicate_by_link: autoMergeDedupByLink,
			skip_invalid: true,
			pretty_json: true
		});
	}

	async function handleRunEditorLinkDedup() {
		if (!editorRef || isDeduplicatingLinks) return;
		isDeduplicatingLinks = true;
		try {
			await editorRef.deduplicateByLink();
		} finally {
			isDeduplicatingLinks = false;
		}
	}

	async function handleSubmitTextEditor() {
		const latestContent = editorRef?.flush() ?? editorContent;
		if (!hasNonWhitespace(latestContent) || isSubmittingEditor) return;
		const verifiedAnalysis = editorSnapshot.isProcessing
			? analyzeCsvJsonContent(latestContent, editorFormatSelector)
			: editorDataAnalysis;
		if (!verifiedAnalysis.valid) {
			const invalidMsg =
				verifiedAnalysis.error || 'Only valid CSV or JSON data is allowed.';
			editorReceipt = null;
			editorErrorMsg = invalidMsg;
			appendLog('WARN', `Text editor validation rejected: ${invalidMsg}`);
			notify('error', 'INVALID FORMAT', invalidMsg, 6000);
			return;
		}
		if (!(await ensureRustReady('editor'))) return;

		isSubmittingEditor = true;
		editorErrorMsg = null;

		try {
			const fallbackDigest =
				!editorSnapshot.isProcessing &&
				editorSnapshot.sha256 &&
				editorSnapshot.sha256 !== 'calculating...'
					? editorSnapshot.sha256
					: await computeSha256(latestContent);
			const { filename, format, response } = await uploadTextEditorPayload(
				latestContent,
				editorFormatSelector
			);
			const savedMeta = response.files?.[0];
			const savedIp = response.client_ip || savedMeta?.client_ip || clientIp;
			const savedSession = response.session || savedMeta?.session || nextSession;
			const savedRel = savedMeta?.relative_path || `${savedIp}/${savedSession}/${format.ext}/${filename}`;
			const digest = savedMeta?.sha256 || fallbackDigest;
			const summary = `${format.label} · ${formatBytes(savedMeta?.bytes ?? editorByteSize)} · ${verifiedAnalysis.recordCount} rec -> media/${savedRel}`;

			clientIp = savedIp;
			sessionOriginalNames = {
				...sessionOriginalNames,
				[savedRel]: editorLoadedFilename || filename
			};
			latestUploadedPaths = [savedRel, ...latestUploadedPaths.filter((p) => p !== savedRel)].slice(0, 2000);

			editorReceipt = {
				id: `ed-${Date.now()}`,
				session: 'editor',
				target: `${savedIp}/${savedSession}`,
				summary,
				digest,
				submittedAt: formatTimestamp()
			};

			appendLog(
				'SUBMIT',
				`[TEXT EDITOR SUBMITTED] ${savedIp}/${savedSession}: ${filename} -> media/${savedRel}`
			);
			notify(
				'success',
				`SAVED TO ${savedSession.toUpperCase()}`,
				`Saved ${filename} -> media/${savedRel} (${format.label}).`,
				5000
			);
			await refreshRustHealth(false);
			await refreshMediaInventory(true);

			if (autoMergeEnabled) {
				await runAutoMergeAfterUpload(savedIp, savedSession);
			}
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

		const controller = new AbortController();
		uploadAbortController = controller;
		isUploadingToRust = true;
		uploadErrorMsg = null;
		uploadProgress = {
			clientIp,
			session: nextSession,
			sessionNumber: 0,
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
			savedFiles: [],
			errors: []
		};

		appendLog(
			'SUBMIT',
			`Streaming ${attachedFiles.length} file(s) (${formatBytes(uploaderStats.totalBytes)}) -> media/${clientIp}/${nextSession}/`
		);

		try {
			const result = await uploadFilesInParallel(attachedFiles, undefined, {
				concurrency: 6,
				signal: controller.signal,
				onProgress: (prog) => {
					uploadProgress = prog;
				}
			});

			uploadProgress = result;
			if (result.clientIp) clientIp = result.clientIp;
			const activeUploadSession = result.session || nextSession;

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
				const destLabel = `media/${clientIp}/${activeUploadSession}/`;
				const sampleNames =
					result.savedPaths.length > 0
						? ` · ${result.savedPaths
								.slice(0, 2)
								.map((p) => `media/${p}`)
								.join(', ')}${result.uploadedFiles > 2 ? ` (+${result.uploadedFiles - 2} hashed)` : ''}`
						: '';
				const summary = `${result.uploadedFiles}/${result.totalFiles} saved (${formatBytes(result.uploadedBytes)}) · ${result.throughputMbS} MB/s -> ${destLabel}${sampleNames}`;

				uploaderReceipt = {
					id: `up-${Date.now()}`,
					session: 'uploader',
					target: `${clientIp}/${activeUploadSession}`,
					summary,
					digest,
					submittedAt: formatTimestamp()
				};

				// Track saved server paths and original filename mappings for post-upload Merge & Vault
				if (result.savedFiles.length > 0) {
					const nextMap = { ...sessionOriginalNames };
					const savedByOrigName = new Map<string, string>();
					const batchPaths: string[] = [];
					for (const sf of result.savedFiles) {
						nextMap[sf.relative_path] = sf.original_name;
						batchPaths.push(sf.relative_path);
						savedByOrigName.set(sf.original_name, sf.relative_path);
					}
					sessionOriginalNames = nextMap;
					latestUploadedPaths = batchPaths;
					attachedFiles = attachedFiles.map((item) => {
						const key = item.relativePath || item.name;
						const storedRel = savedByOrigName.get(key) ?? savedByOrigName.get(item.name);
						return storedRel
							? { ...item, uploadedToMedia: true, storedRelativePath: storedRel }
							: item;
					});
				} else if (result.savedPaths.length > 0) {
					latestUploadedPaths = [...result.savedPaths];
				}

				if (result.failedFiles > 0) {
					const reason = result.errors[0] ?? 'check server log';
					uploadErrorMsg = `${result.failedFiles} file(s) failed: ${reason}`;
					appendLog('WARN', `Rust upload partial: ${result.uploadedFiles}/${result.totalFiles} saved into ${destLabel}, ${result.failedFiles} failed`);
					notify(
						'warning',
						`UPLOAD PARTIAL (${activeUploadSession.toUpperCase()})`,
						`Saved ${result.uploadedFiles}/${result.totalFiles} file(s) -> ${destLabel}, ${result.failedFiles} failed.`,
						5500
					);
				} else {
					appendLog('SUBMIT', `[RUST MEDIA UPLOADED] ${summary}`);
					notify(
						'success',
						`UPLOADED TO ${activeUploadSession.toUpperCase()}`,
						`Saved ${result.uploadedFiles} file(s) -> ${destLabel} (${result.throughputMbS} MB/s).`,
						4500
					);
				}

				await refreshRustHealth(false);
				await refreshMediaInventory(true);

				if (autoMergeEnabled && result.uploadedFiles > 0) {
					await runAutoMergeAfterUpload(clientIp, activeUploadSession);
				}
			}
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

	async function handleRunMerge(req: MergeRequest) {
		if (isMerging) return;
		const liveHealth = await fetchRustHealth();
		rustHealth = liveHealth;
		if (!liveHealth?.ok) {
			const msg = 'Rust backend is OFFLINE. Start the backend service to merge uploaded files.';
			mergeError = msg;
			notify('error', 'RUST ENGINE OFFLINE', msg, 5500);
			return;
		}

		isMerging = true;
		mergeError = null;
		appendLog('SUBMIT', `Merging uploaded files (${req.mode.toUpperCase()}) into single unified dataset...`);

		try {
			const result = await mergeUploadedMedia(req);
			lastMergeResult = result;
			lastMergeSeq += 1;
			inlinePreviewExpanded = true;
			asideRenaming = false;
			asideRenameErr = null;
			sessionOriginalNames = {
				...sessionOriginalNames,
				[result.stored_file.relative_path]: result.stored_file.original_name
			};

			appendLog(
				'SUBMIT',
				`[MERGED ${result.output_format.toUpperCase()}] ${result.merged_file_count} file(s) -> ${result.record_count} record(s) saved to media/${result.stored_file.relative_path}`
			);
			notify(
				result.skipped_count > 0 ? 'warning' : 'success',
				'UNIFIED MERGE COMPLETE',
				`Merged ${result.merged_file_count} file(s) (${result.record_count} rec) -> media/${result.stored_file.relative_path} (${formatBytes(result.stored_file.bytes)}).`,
				5500
			);
			await refreshMediaInventory(true);
		} catch (err) {
			const msg = err instanceof Error ? err.message : 'Unable to merge uploaded files';
			mergeError = msg;
			appendLog('WARN', `Merge failed: ${msg}`);
			notify('error', 'MERGE FAILED', msg, 6000);
		} finally {
			isMerging = false;
		}
	}

	async function handleQuickPostUploadMerge(scope: 'latest' | 'all', mode: MergeMode) {
		const targetPaths =
			scope === 'latest' && latestUploadedPaths.length > 0
				? latestUploadedPaths.filter((p) => {
						if (mode === 'csv') return p.endsWith('.csv');
						if (mode === 'json') return p.endsWith('.json');
						return p.endsWith('.csv') || p.endsWith('.json');
					})
				: undefined;

		setSession('merge');
		await handleRunMerge({
			mode,
			paths: targetPaths,
			scope: scope === 'all' ? 'ip' : undefined,
			client_ip: clientIp,
			include_source: false,
			deduplicate: false,
			deduplicate_by_link: autoMergeDedupByLink,
			skip_invalid: true,
			pretty_json: true
		});
	}

	async function handleRenameMediaFile(
		oldPath: string,
		newName: string
	): Promise<MediaEntryInfo> {
		const res = await renameMediaFile(oldPath, newName);
		const updated = res.entry;

		const nextMap = { ...sessionOriginalNames };
		delete nextMap[oldPath];
		nextMap[updated.relative_path] = updated.filename;
		sessionOriginalNames = nextMap;

		latestUploadedPaths = latestUploadedPaths.map((p) =>
			p === oldPath ? updated.relative_path : p
		);

		if (lastMergeResult && lastMergeResult.stored_file.relative_path === oldPath) {
			const updatedRelDir = updated.relative_path;
			const oldStored = lastMergeResult.stored_file.stored_path;
			const oldPrefix = oldStored.endsWith(oldPath)
				? oldStored.slice(0, oldStored.length - oldPath.length)
				: '';
			lastMergeResult = {
				...lastMergeResult,
				stored_file: {
					...lastMergeResult.stored_file,
					original_name: updated.filename,
					relative_path: updatedRelDir,
					stored_path: oldPrefix ? `${oldPrefix}${updatedRelDir}` : updatedRelDir
				}
			};
			asideRenaming = false;
			asideRenameErr = null;
		}

		mediaEntries = mediaEntries.map((entry) =>
			entry.relative_path === oldPath ? updated : entry
		);

		appendLog('FILE', `Renamed media/${oldPath} -> ${updated.filename}`);
		notify('success', 'FILE RENAMED', `Saved as ${updated.filename}`);
		await refreshMediaInventory(true);
		return updated;
	}

	function stripExtForRename(name: string): string {
		const lower = name.toLowerCase();
		if (lower.endsWith('.csv')) return name.slice(0, -4);
		if (lower.endsWith('.json')) return name.slice(0, -5);
		return name;
	}

	async function startAsideRename() {
		if (!lastMergeResult) return;
		asideRenameDraft = stripExtForRename(lastMergeResult.stored_file.original_name);
		asideRenameErr = null;
		asideRenaming = true;
		await tick();
		asideRenameInputEl?.focus();
		asideRenameInputEl?.select();
	}

	async function submitAsideRename() {
		if (!lastMergeResult || asideRenameBusy) return;
		const trimmed = asideRenameDraft.trim();
		if (!trimmed) {
			asideRenameErr = 'Filename cannot be empty.';
			return;
		}
		asideRenameBusy = true;
		asideRenameErr = null;
		try {
			await handleRenameMediaFile(lastMergeResult.stored_file.relative_path, trimmed);
			asideRenaming = false;
		} catch (err) {
			asideRenameErr = err instanceof Error ? err.message : 'Rename failed';
		} finally {
			asideRenameBusy = false;
		}
	}

	async function focusInlineMergedPreview() {
		inlinePreviewExpanded = true;
		await tick();
		const el =
			document.getElementById('inline-merged-preview') ??
			document.getElementById('vault-output-preview');
		if (el) {
			el.scrollIntoView({ behavior: 'smooth', block: 'start' });
		} else {
			setSession('merge');
		}
	}

	async function handleDeleteMediaPaths(paths: string[]) {
		if (paths.length === 0) return;
		try {
			const res = await deleteMediaFiles(paths);
			const deletedSet = new Set(res.deleted);
			latestUploadedPaths = latestUploadedPaths.filter((p) => !deletedSet.has(p));
			if (lastMergeResult && deletedSet.has(lastMergeResult.stored_file.relative_path)) {
				lastMergeResult = null;
			}
			appendLog('FILE', `Deleted ${res.deleted_count} file(s) from media/`);
			notify(
				res.errors.length > 0 ? 'warning' : 'info',
				'MEDIA FILES DELETED',
				`Deleted ${res.deleted_count} file(s) from server media/.`
			);
			await refreshMediaInventory(true);
		} catch (err) {
			const msg = err instanceof Error ? err.message : 'Failed deleting media files';
			notify('error', 'DELETE FAILED', msg);
		}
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
	<title>JUTAK // Preprocessing Console (/preprocessing)</title>
</svelte:head>

<div class="preprocessing-page">
	<!-- Compact Studio Control Header + Session Switcher -->
	<section class="cyber-panel studio-bar" aria-label="Preprocessing data console and session switcher">
		<div class="studio-title-group">
			<div class="studio-title-row">
				<h1 class="page-title display-font">Preprocessing Data Console</h1>
				<div class="format-pair">
					<span class="cyber-badge cyber-badge-csv">CSV</span>
					<span class="cyber-badge cyber-badge-json">JSON</span>
				</div>
			</div>
			<p class="page-subtitle">
				Files save under <code>media/{clientIp}/{nextSession}/</code> and auto-merge into unified <strong>CSV</strong> or <strong>JSON</strong>.
			</p>
		</div>

		<div class="switch-cluster" role="tablist" aria-label="Console workspace mode">
			<button
				type="button"
				role="tab"
				aria-selected={activeSession === 'uploader'}
				class="session-opt"
				class:session-opt-active={activeSession === 'uploader'}
				onclick={() => setSession('uploader')}
			>
				<CyberIcon name="upload" size={14} />
				<span>File Uploader</span>
				{#if attachedFiles.length > 0}
					<span class="tab-count mono">{attachedFiles.length}</span>
				{/if}
			</button>

			<button
				type="button"
				role="tab"
				aria-selected={activeSession === 'editor'}
				class="session-opt"
				class:session-opt-active={activeSession === 'editor'}
				onclick={() => setSession('editor')}
			>
				<CyberIcon name="code" size={14} />
				<span>Text Editor</span>
			</button>

			<button
				type="button"
				role="tab"
				aria-selected={activeSession === 'merge'}
				class="session-opt"
				class:session-opt-active={activeSession === 'merge'}
				onclick={() => setSession('merge')}
			>
				<CyberIcon name="layers" size={14} />
				<span>Merge &amp; Vault</span>
				{#if uploadedSourceTotal > 0}
					<span class="tab-count tab-count-ready mono">{uploadedSourceTotal}</span>
				{/if}
			</button>
		</div>

		<div class="session-identity-cluster">
			<div class="ip-session-badge mono" title={`Storage root: media/${clientIp}/${nextSession}/`}>
				<span class="id-label">IP</span>
				<span class="id-val">{clientIp}</span>
				<span class="id-sep">·</span>
				<span class="id-sesi">{nextSession}</span>
			</div>

			<div class="merge-format-switch" role="group" aria-label="Desired unified merge output format">
				<span class="mf-label">Merge Output:</span>
				<button
					type="button"
					class="mf-btn"
					class:mf-active-json={desiredMergeFormat === 'json'}
					onclick={() => (desiredMergeFormat = 'json')}
					title="Unify all uploaded CSV & JSON files into 1 .json file"
				>
					JSON
				</button>
				<button
					type="button"
					class="mf-btn"
					class:mf-active-csv={desiredMergeFormat === 'csv'}
					onclick={() => (desiredMergeFormat = 'csv')}
					title="Unify all uploaded CSV & JSON files into 1 .csv file"
				>
					CSV
				</button>
			</div>
		</div>
	</section>

	<!-- Subtle 3-Step Pipeline Indicator -->
	<div class="workflow-strip mono" aria-label="Dataset workflow steps">
		<span class="wf-step" class:wf-active={activeSession !== 'merge'} class:wf-done={uploadedSourceTotal > 0}>
			<span class="wf-num">1</span>
			<span>Queue or Author CSV / JSON</span>
		</span>
		<span class="wf-arrow" aria-hidden="true">-&gt;</span>
		<span class="wf-step" class:wf-active={isUploadingToRust || isSubmittingEditor} class:wf-done={uploadedSourceTotal > 0}>
			<span class="wf-num">2</span>
			<span>Upload -&gt; media/{clientIp}/{nextSession}/ ({uploadedSourceTotal})</span>
		</span>
		<span class="wf-arrow" aria-hidden="true">-&gt;</span>
		<button
			type="button"
			class="wf-step wf-step-btn"
			class:wf-active={activeSession === 'merge' || isMerging}
			class:wf-done={mediaMergedCount > 0}
			onclick={() => setSession('merge')}
			title={uploadedSourceTotal > 0
				? 'Open Merge & Vault to inspect or export unified file'
				: 'Upload files first to auto-merge into 1 CSV/JSON'}
		>
			<span class="wf-num">3</span>
			<span>
				{autoMergeEnabled
					? `Auto-Merge -> 1 ${desiredMergeFormat.toUpperCase()} (${mediaMergedCount})`
					: `Merge into 1 ${desiredMergeFormat.toUpperCase()} (${mediaMergedCount})`}
			</span>
		</button>
	</div>

	<!-- Active Session Workspace + Session-Scoped Analyzer & Submit -->
	<div class="session-workspace">
		<div class="primary-pane">
			{#if activeSession === 'editor'}
				<UniversalHtmlEditor
					bind:this={editorRef}
					bind:value={editorContent}
					bind:formatSelector={editorFormatSelector}
					activeFilename={editorLoadedFilename}
					theme={themeCtx?.current ?? 'dark'}
					onLog={appendLog}
					onSubmitToMedia={handleSubmitTextEditor}
					onSnapshotChange={(snap) => (editorSnapshot = snap)}
				/>

				<LinkAuditPanel
					audit={editorSnapshot.linkAudit ?? null}
					isBusy={editorSnapshot.isProcessing}
					bind:expanded={linkAuditExpanded}
					bind:selectedColumn={linkAuditColumn}
					bind:respectRejectedStatus={linkRespectRejected}
					canDeduplicate={true}
					isDeduplicating={isDeduplicatingLinks}
					onReaudit={(col, rej) => void editorRef?.reauditLinks(col, rej)}
					onDeduplicate={handleRunEditorLinkDedup}
					onJumpToLine={(line) => editorRef?.jumpToLine(line)}
					onCheckCandidate={(candidate, col, rej) =>
						editorRef
							? editorRef.checkCandidateLink(candidate, col, rej)
							: { found: false, canonical: '' }}
				/>

				{#if lastMergePreviewItem}
					<div id="inline-merged-preview">
						<MediaOutputPreview
							item={lastMergePreviewItem}
							bind:expanded={inlinePreviewExpanded}
							collapsible={true}
							showOpenStudio={true}
							theme={themeCtx?.current ?? 'dark'}
							onRename={handleRenameMediaFile}
							onOpenInEditor={handleLoadContentToEditor}
							onOpenStudio={() => setSession('merge')}
							onLog={appendLog}
						/>
					</div>
				{/if}
			{:else if activeSession === 'uploader'}
				<FileDropzone
					files={attachedFiles}
					{selectedFileId}
					{loadingFileId}
					onAddFiles={handleAddFiles}
					onRemoveFile={handleRemoveFile}
					onRemoveFiles={handleRemoveFiles}
					onClearFiles={handleClearFiles}
					onSelectFile={(id) => (selectedFileId = id)}
					onLoadToEditor={handleLoadQueuedFileToEditor}
				/>

				{#if lastMergePreviewItem}
					<div id="inline-merged-preview">
						<MediaOutputPreview
							item={lastMergePreviewItem}
							bind:expanded={inlinePreviewExpanded}
							collapsible={true}
							showOpenStudio={true}
							theme={themeCtx?.current ?? 'dark'}
							onRename={handleRenameMediaFile}
							onOpenInEditor={handleLoadContentToEditor}
							onOpenStudio={() => setSession('merge')}
							onLog={appendLog}
						/>
					</div>
				{/if}

				<FilePreviewStage
					files={attachedFiles}
					{selectedFileId}
					theme={themeCtx?.current ?? 'dark'}
					onSelectFile={(id) => (selectedFileId = id)}
					onEnsurePrepared={ensureFilesPrepared}
				/>
			{:else}
				<UploadedMergePanel
					{mediaEntries}
					{clientIp}
					{nextSession}
					sessions={mediaSessions}
					desiredFormat={desiredMergeFormat}
					csvCount={mediaCsvCount}
					jsonCount={mediaJsonCount}
					mergedCount={mediaMergedCount}
					totalBytes={mediaTotalBytes}
					queuedCount={attachedFiles.length}
					{isLoadingMedia}
					{isMerging}
					{latestUploadedPaths}
					{sessionOriginalNames}
					{lastMergeResult}
					{lastMergeSeq}
					{mergeError}
					theme={themeCtx?.current ?? 'dark'}
					onRefreshMedia={() => refreshMediaInventory(false)}
					onRunMerge={handleRunMerge}
					onRenameMediaFile={handleRenameMediaFile}
					onDeleteMediaPaths={handleDeleteMediaPaths}
					onLoadContentToEditor={handleLoadContentToEditor}
					onSwitchToUploader={() => setSession('uploader')}
					onSwitchToEditor={() => setSession('editor')}
					onLog={appendLog}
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

			{#snippet asideMergeActions(result: MergeResponse, stacked = false)}
				<div class="pum-name-row mono" title={result.stored_file.relative_path}>
					{result.stored_file.original_name}
				</div>
				{#if asideRenaming}
					<div class="pum-rename-form">
						<input
							bind:this={asideRenameInputEl}
							type="text"
							class="cyber-input pum-rename-input mono"
							bind:value={asideRenameDraft}
							onkeydown={(e) => {
								if (e.key === 'Enter') {
									e.preventDefault();
									void submitAsideRename();
								} else if (e.key === 'Escape') {
									e.preventDefault();
									asideRenaming = false;
								}
							}}
							disabled={asideRenameBusy}
							aria-label="Rename merged output file"
						/>
						<span class="am-ext mono">.{result.output_format}</span>
						<button
							type="button"
							class="cyber-btn cyber-btn-primary btn-compact"
							disabled={asideRenameBusy}
							onclick={submitAsideRename}
						>
							<span>{asideRenameBusy ? 'Saving...' : 'Save'}</span>
						</button>
						<button
							type="button"
							class="cyber-btn cyber-btn-ghost btn-compact"
							disabled={asideRenameBusy}
							onclick={() => (asideRenaming = false)}
						>
							<span>Cancel</span>
						</button>
					</div>
					{#if asideRenameErr}
						<div class="pum-rename-err mono" role="alert">{asideRenameErr}</div>
					{/if}
				{/if}
				<div class={stacked ? 'pum-actions' : 'ami-actions'}>
					<button
						type="button"
						class="cyber-btn btn-compact"
						onclick={focusInlineMergedPreview}
					>
						<CyberIcon name="eye" size={13} />
						<span>{stacked ? 'Preview Merged Result' : 'Preview'}</span>
					</button>
					{#if !asideRenaming}
						<button
							type="button"
							class="cyber-btn btn-compact"
							onclick={startAsideRename}
						>
							<CyberIcon name="edit" size={13} />
							<span>{stacked ? 'Rename Output File' : 'Rename'}</span>
						</button>
					{/if}
					<a
						href={getMediaDownloadUrl(result.stored_file.relative_path, result.stored_file.original_name)}
						download={result.stored_file.original_name}
						class="cyber-btn cyber-btn-primary btn-compact"
					>
						<CyberIcon name="download" size={13} />
						<span>{stacked ? `Download .${result.output_format.toUpperCase()}` : 'Download'}</span>
					</a>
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
									media/{clientIp}/{nextSession}/{editorFormatInfo.ext}/&lt;sha256(ts:{editorFormatInfo.ext})&gt;.{editorFormatInfo.ext}
								</span>
							</div>
							<div class="digest-hash mono" title={editorSha256}>SHA-256: {editorSha256}</div>
						</div>

						<div class="auto-merge-box">
							<label class="auto-merge-check">
								<input type="checkbox" class="cyber-checkbox" bind:checked={autoMergeEnabled} />
								<span>Auto-merge all uploaded files on submit</span>
							</label>
							{#if autoMergeEnabled}
								<div class="auto-merge-row">
									<span class="am-label">Target:</span>
									<div class="am-pills">
										<button
											type="button"
											class="am-pill"
											class:active={desiredMergeFormat === 'json'}
											onclick={() => (desiredMergeFormat = 'json')}
										>
											1 .JSON
										</button>
										<button
											type="button"
											class="am-pill"
											class:active={desiredMergeFormat === 'csv'}
											onclick={() => (desiredMergeFormat = 'csv')}
										>
											1 .CSV
										</button>
									</div>
								</div>
								<label class="auto-merge-name-row">
									<span class="am-label">Output Name:</span>
									<div class="am-name-wrap">
										<input
											type="text"
											class="cyber-input am-name-input mono"
											bind:value={autoMergeOutputName}
											placeholder="auto hash"
											aria-label="Merged output filename"
										/>
										<span class="am-ext mono">.{desiredMergeFormat}</span>
									</div>
								</label>
								<label class="auto-merge-check">
									<input type="checkbox" class="cyber-checkbox" bind:checked={autoMergeDedupByLink} />
									<span>Deduplicate link (bentuk_catat)</span>
								</label>
							{/if}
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
								disabled={!hasNonWhitespace(editorContent) || isSubmittingEditor || isMerging}
								onclick={handleSubmitTextEditor}
							>
								<CyberIcon name="send" size={15} />
								<span>
									{isSubmittingEditor
										? `Saving to ${nextSession}/...`
										: isMerging
											? `Auto-merging -> .${desiredMergeFormat.toUpperCase()}...`
											: autoMergeEnabled
												? `Submit -> ${nextSession}/ & Merge .${desiredMergeFormat.toUpperCase()}`
												: `Submit ${editorFormatInfo.ext.toUpperCase()} -> ${nextSession}/`}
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

						{#if isMerging}
							<PreviewProgressBar
								mode="loading"
								indeterminate={true}
								title={`Auto-merging -> 1 .${desiredMergeFormat.toUpperCase()}...`}
								detail="Combining uploaded datasets on Rust backend"
							/>
						{/if}

						{#if editorErrorMsg}
							<div class="error-card" role="alert">
								{editorErrorMsg}
							</div>
						{/if}

						{#if mergeError}
							<div class="error-card" role="alert">
								Merge error: {mergeError}
							</div>
						{/if}

						{#if editorReceipt}
							<div class="receipt-card" role="status">
								<div class="receipt-title">
									<CyberIcon name="check" size={14} />
									<span>Saved ({editorReceipt.target})</span>
									<span class="receipt-time mono">{editorReceipt.submittedAt}</span>
								</div>
								<div class="receipt-line mono">{editorReceipt.summary}</div>
								<div class="receipt-hash mono">SHA-256: {editorReceipt.digest.slice(0, 24)}...</div>
								{#if lastMergeResult}
									<div class="auto-merged-inline">
										<div class="ami-title">
											<CyberIcon name="layers" size={13} />
											<span>Auto-Merged -> {lastMergeResult.record_count} rec (.{lastMergeResult.output_format.toUpperCase()})</span>
										</div>
										{@render asideMergeActions(lastMergeResult, false)}
									</div>
								{:else if uploadedSourceTotal > 0}
									<button
										type="button"
										class="cyber-btn btn-compact merge-jump-btn"
										onclick={() => setSession('merge')}
									>
										<CyberIcon name="layers" size={13} />
										<span>Merge Uploaded Files ({uploadedSourceTotal}) -></span>
									</button>
								{/if}
							</div>
						{/if}
					</div>
				</section>
			{:else if activeSession === 'uploader'}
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
									{#if uploaderStats.fileCount > 0 && uploaderStats.inspectedCount < uploaderStats.fileCount}
										<span class="stat-sub mono">
											{uploaderStats.inspectedCount}/{uploaderStats.fileCount} inspected
										</span>
									{/if}
								</div>
							</div>

							{#if uploaderStats.fileCount > 0 && uploaderStats.inspectedCount < uploaderStats.fileCount}
								{@const anyAnalyzing = attachedFiles.some((f) => f.status === 'analyzing')}
								{@const inspectPct = Math.round(
									(uploaderStats.inspectedCount / uploaderStats.fileCount) * 100
								)}
								<PreviewProgressBar
									mode={anyAnalyzing ? 'loading' : 'partial'}
									percent={inspectPct}
									title={anyAnalyzing
										? `Inspecting queued files (${uploaderStats.inspectedCount} / ${uploaderStats.fileCount})...`
										: `${uploaderStats.inspectedCount} of ${uploaderStats.fileCount} queued files inspected`}
									detail={anyAnalyzing
										? 'Parsing CSV/JSON headers and record counts'
										: 'Remaining queued files will still be uploaded & merged completely.'}
									primaryActionLabel={anyAnalyzing ? undefined : `Inspect All (${uploaderStats.fileCount})`}
									onPrimaryAction={() =>
										void ensureFilesPrepared(
											attachedFiles.filter((f) => f.status === 'queued').map((f) => f.id)
										)}
								/>
							{/if}

							<div class="digest-box">
								<div class="digest-head">
									<span class="digest-label">Target Directory</span>
									<span class="digest-dest mono">media/{clientIp}/{nextSession}/&#123;csv,json&#125;/</span>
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

						<div class="auto-merge-box">
							<label class="auto-merge-check">
								<input type="checkbox" class="cyber-checkbox" bind:checked={autoMergeEnabled} />
								<span>Auto-merge all uploaded files right after upload</span>
							</label>
							{#if autoMergeEnabled}
								<div class="auto-merge-row">
									<span class="am-label">Format:</span>
									<div class="am-pills">
										<button
											type="button"
											class="am-pill"
											class:active={desiredMergeFormat === 'json'}
											onclick={() => (desiredMergeFormat = 'json')}
										>
											Unified .JSON
										</button>
										<button
											type="button"
											class="am-pill"
											class:active={desiredMergeFormat === 'csv'}
											onclick={() => (desiredMergeFormat = 'csv')}
										>
											Unified .CSV
										</button>
									</div>
								</div>
								<div class="auto-merge-row">
									<span class="am-label">Scope:</span>
									<div class="am-pills">
										<button
											type="button"
											class="am-pill"
											class:active={autoMergeScope === 'all'}
											onclick={() => (autoMergeScope = 'all')}
										>
											All Network
										</button>
										<button
											type="button"
											class="am-pill"
											class:active={autoMergeScope === 'ip'}
											onclick={() => (autoMergeScope = 'ip')}
										>
											All ({clientIp})
										</button>
										<button
											type="button"
											class="am-pill"
											class:active={autoMergeScope === 'session'}
											onclick={() => (autoMergeScope = 'session')}
										>
											Only {nextSession}
										</button>
									</div>
								</div>
								<label class="auto-merge-name-row">
									<span class="am-label">Output Name:</span>
									<div class="am-name-wrap">
										<input
											type="text"
											class="cyber-input am-name-input mono"
											bind:value={autoMergeOutputName}
											placeholder="auto hash (or custom name)"
											aria-label="Merged output filename"
										/>
										<span class="am-ext mono">.{desiredMergeFormat}</span>
									</div>
								</label>
								<label class="auto-merge-check">
									<input type="checkbox" class="cyber-checkbox" bind:checked={autoMergeDedupByLink} />
									<span>Deduplicate link saat auto-merge (bentuk_catat)</span>
								</label>
							{/if}
						</div>

						<div class="submit-box">
							<button
								id="submit-file-uploader"
								type="button"
								class="cyber-btn cyber-btn-primary submit-btn"
								disabled={attachedFiles.length === 0 || isUploadingToRust || isMerging}
								onclick={handleSubmitFileUploader}
							>
								<CyberIcon name="upload" size={15} />
								<span>
									{isUploadingToRust
										? `Uploading ${uploadProgress?.uploadedFiles ?? 0}/${attachedFiles.length} -> ${nextSession}/...`
										: isMerging
											? `Auto-merging into 1 .${desiredMergeFormat.toUpperCase()}...`
											: attachedFiles.length > 0
												? autoMergeEnabled
													? `Upload ${attachedFiles.length} -> ${nextSession}/ & Merge .${desiredMergeFormat.toUpperCase()}`
													: `Upload ${attachedFiles.length} File(s) -> ${nextSession}/`
												: `Upload Files -> ${nextSession}/`}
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

						{#if uploadProgress && (isUploadingToRust || uploadProgress.completedBatches > 0 || uploadProgress.uploadedBytes > 0)}
							{@const bytePct =
								uploadProgress.totalBytes > 0
									? Math.min(100, Math.round((uploadProgress.uploadedBytes / uploadProgress.totalBytes) * 100))
									: uploadProgress.totalFiles > 0
										? Math.round((uploadProgress.uploadedFiles / uploadProgress.totalFiles) * 100)
										: 0}
							{@const allFailed =
								!isUploadingToRust &&
								uploadProgress.uploadedFiles === 0 &&
								uploadProgress.failedFiles > 0}
							{@const hasPartialFail = uploadProgress.failedFiles > 0 && uploadProgress.uploadedFiles > 0}
							<div class="upload-progress-box mono">
								<div class="progress-meta">
									<span>
										{uploadProgress.uploadedFiles} / {uploadProgress.totalFiles} Files ·
										{formatBytes(uploadProgress.uploadedBytes)} / {formatBytes(uploadProgress.totalBytes)}
									</span>
									<span>
										{#if uploadProgress.failedFiles > 0}
											{bytePct}% · {uploadProgress.failedFiles} failed
										{:else}
											{bytePct}% · {uploadProgress.throughputMbS} MB/s
										{/if}
									</span>
								</div>
								{#if uploadProgress.currentChunk && uploadProgress.totalChunks}
									<div class="progress-meta">
										<span>
											Chunk {uploadProgress.currentChunk}/{uploadProgress.totalChunks} ·
											{uploadProgress.currentFileName ?? ''}
										</span>
									</div>
								{/if}
								<div class="progress-track">
									<div
										class="progress-fill"
										class:progress-fill-error={allFailed}
										class:progress-fill-warn={hasPartialFail}
										style={`width: ${allFailed ? 100 : bytePct}%`}
									></div>
								</div>
							</div>
						{/if}

						{#if isMerging}
							<PreviewProgressBar
								mode="loading"
								indeterminate={true}
								title={`Auto-merging all uploaded files -> 1 .${desiredMergeFormat.toUpperCase()}...`}
								detail="Unifying schemas and records on Rust backend"
							/>
						{/if}

						{#if uploadErrorMsg}
							<div class="error-card" role="alert">
								{uploadErrorMsg}
							</div>
						{/if}

						{#if mergeError}
							<div class="error-card" role="alert">
								Merge error: {mergeError}
							</div>
						{/if}

						{#if uploaderReceipt}
							<div class="receipt-card" role="status">
								<div class="receipt-title">
									<CyberIcon name="check" size={14} />
									<span>Upload Complete ({uploaderReceipt.target})</span>
									<span class="receipt-time mono">{uploaderReceipt.submittedAt}</span>
								</div>
								<div class="receipt-line mono">{uploaderReceipt.summary}</div>
								<div class="receipt-hash mono">Manifest: {uploaderReceipt.digest.slice(0, 24)}...</div>
							</div>
						{/if}

						{#if lastMergeResult}
							<div class="post-upload-merge-card">
								<div class="pum-head">
									<CyberIcon name="layers" size={14} />
									<span>Unified Output Ready</span>
									<span
										class="cyber-badge"
										class:cyber-badge-csv={lastMergeResult.output_format === 'csv'}
										class:cyber-badge-json={lastMergeResult.output_format === 'json'}
									>
										1 .{lastMergeResult.output_format.toUpperCase()} · {lastMergeResult.record_count} rec
									</span>
								</div>
								<p class="pum-desc mono">
									Merged {lastMergeResult.merged_file_count} uploaded file(s) -&gt; media/{lastMergeResult.stored_file.relative_path} ({formatBytes(lastMergeResult.stored_file.bytes)})
								</p>
								{@render asideMergeActions(lastMergeResult, true)}
								<button
									type="button"
									class="cyber-btn cyber-btn-ghost btn-compact merge-jump-btn"
									onclick={() => setSession('merge')}
								>
									<span>Open Merge &amp; Vault Studio -></span>
								</button>
							</div>
						{:else if uploadedSourceTotal > 0}
							<div class="post-upload-merge-card">
								<div class="pum-head">
									<CyberIcon name="layers" size={14} />
									<span>Ready to Merge Uploaded Data</span>
									<span class="cyber-badge cyber-badge-csv">{uploadedSourceTotal} in media/{clientIp}/</span>
								</div>
								<p class="pum-desc">
									Combine all uploaded CSV + JSON files into 1 unified CSV or JSON file.
								</p>
								<div class="pum-actions">
									<button
										type="button"
										class="cyber-btn cyber-btn-primary btn-compact"
										disabled={isMerging}
										onclick={() => handleQuickPostUploadMerge('all', 'all_to_json')}
									>
										<CyberIcon name="layers" size={13} />
										<span>Unify All ({uploadedSourceTotal}) -&gt; 1 .JSON</span>
									</button>
									<button
										type="button"
										class="cyber-btn btn-compact"
										disabled={isMerging}
										onclick={() => handleQuickPostUploadMerge('all', 'all_to_csv')}
									>
										<CyberIcon name="layers" size={13} />
										<span>Unify All ({uploadedSourceTotal}) -&gt; 1 .CSV</span>
									</button>

									{#if latestCsvCount > 0 || latestJsonCount > 0}
										<button
											type="button"
											class="cyber-btn cyber-btn-ghost btn-compact"
											disabled={isMerging}
											onclick={() => handleQuickPostUploadMerge('latest', desiredMergeFormat === 'csv' ? 'all_to_csv' : 'all_to_json')}
										>
											<span>Merge Latest Batch ({latestCsvCount + latestJsonCount}) -&gt; .{desiredMergeFormat.toUpperCase()}</span>
										</button>
									{/if}

									<button
										type="button"
										class="cyber-btn cyber-btn-ghost btn-compact"
										onclick={() => setSession('merge')}
									>
										<span>Open Merge &amp; Vault Studio -></span>
									</button>
								</div>
							</div>
						{/if}
					</div>
				</section>
			{:else}
				<!-- SESSION C: MERGE & VAULT SUMMARY RAIL -->
				<section class="cyber-panel analyzer-panel" aria-labelledby="merge-rail-heading">
					<header class="cyber-panel-header">
						<div class="terminal-label" id="merge-rail-heading">
							<CyberIcon name="database" size={16} />
							<span>Server Vault Summary</span>
						</div>
						{@render engineBadge()}
					</header>

					<div class="analyzer-body">
						<div class="stat-grid">
							<div class="stat-tile">
								<span class="stat-label">Uploaded CSV</span>
								<span class="stat-val display-font">{mediaCsvCount}</span>
							</div>
							<div class="stat-tile">
								<span class="stat-label">Uploaded JSON</span>
								<span class="stat-val display-font">{mediaJsonCount}</span>
							</div>
							<div class="stat-tile">
								<span class="stat-label">Merged Outputs</span>
								<span class="stat-val display-font stat-ok">{mediaMergedCount}</span>
							</div>
							<div class="stat-tile">
								<span class="stat-label">Vault Size</span>
								<span class="stat-val display-font">{formatBytes(mediaTotalBytes)}</span>
							</div>
						</div>

						<div class="digest-box">
							<div class="digest-head">
								<span class="digest-label">IP &amp; Incremental Sessions</span>
								<span class="digest-dest mono">media/{clientIp}/sesi1..{nextSession}/merged/</span>
							</div>
							<div class="digest-hash mono">
								Active sessions: {mediaSessions.length} · Mixed CSV + JSON files unify into 1 CSV or 1 JSON.
							</div>
						</div>

						{#if lastMergeResult}
							<div class="receipt-card" role="status">
								<div class="receipt-title">
									<CyberIcon name="check" size={14} />
									<span>Last Unified File</span>
									<span class="receipt-time mono">{lastMergeResult.duration_ms}ms</span>
								</div>
								<div class="receipt-line mono">
									{lastMergeResult.merged_file_count} file(s) -> {lastMergeResult.record_count} rec · {formatBytes(lastMergeResult.stored_file.bytes)}
								</div>
								<div class="receipt-hash mono">media/{lastMergeResult.stored_file.relative_path}</div>
								{@render asideMergeActions(lastMergeResult, false)}
							</div>
						{/if}

						<div class="submit-box">
							<button
								type="button"
								class="cyber-btn reset-btn"
								onclick={() => setSession('uploader')}
							>
								<CyberIcon name="upload" size={14} />
								<span>Upload More Files</span>
							</button>
							<button
								type="button"
								class="cyber-btn cyber-btn-ghost reset-btn"
								onclick={() => setSession('editor')}
							>
								<CyberIcon name="code" size={14} />
								<span>Open Text Editor</span>
							</button>
						</div>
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
	.preprocessing-page {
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

	.tab-count {
		padding: 0.08rem 0.38rem;
		border-radius: 999px;
		font-size: 0.65rem;
		font-weight: 700;
		background: var(--badge-bg);
		border: 1px solid var(--border-dim);
		color: var(--text-primary);
	}

	.tab-count-ready {
		background: var(--csv-bg);
		border-color: var(--csv-border);
		color: var(--csv-accent);
	}

	.session-opt-active .tab-count {
		background: rgba(255, 255, 255, 0.22);
		border-color: rgba(255, 255, 255, 0.35);
		color: #ffffff;
	}

	.workflow-strip {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.4rem 0.6rem;
		padding: 0.45rem 0.85rem;
		border-radius: var(--radius-md);
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
		font-size: 0.7rem;
		color: var(--text-muted);
	}

	.wf-step {
		display: inline-flex;
		align-items: center;
		gap: 0.38rem;
		padding: 0.14rem 0.45rem;
		border-radius: 999px;
		border: 1px solid transparent;
	}

	.wf-step-btn {
		background: transparent;
		font-family: inherit;
		font-size: inherit;
		color: inherit;
		cursor: pointer;
		transition: all 140ms ease;
	}

	.wf-step-btn:hover {
		border-color: var(--cyber-sky);
		color: var(--text-heading);
	}

	.wf-num {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 17px;
		height: 17px;
		border-radius: 999px;
		font-size: 0.64rem;
		font-weight: 700;
		background: var(--bg-input);
		border: 1px solid var(--border-dim);
		color: var(--text-secondary);
	}

	.wf-step.wf-done {
		color: var(--csv-accent);
	}

	.wf-step.wf-done .wf-num {
		background: var(--csv-bg);
		border-color: var(--csv-border);
		color: var(--csv-accent);
	}

	.wf-step.wf-active {
		color: var(--text-heading);
		background: var(--bg-hover);
		border-color: var(--border-mid);
	}

	.wf-step.wf-active .wf-num {
		background: linear-gradient(135deg, #0284c7, #2563eb);
		border-color: transparent;
		color: #ffffff;
	}

	.wf-arrow {
		color: var(--text-muted);
		opacity: 0.65;
	}

	.session-identity-cluster {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.45rem;
	}

	.ip-session-badge {
		display: inline-flex;
		align-items: center;
		gap: 0.32rem;
		padding: 0.34rem 0.65rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-mid);
		background: var(--bg-subpanel);
		font-size: 0.72rem;
	}

	.id-label {
		color: var(--text-muted);
		font-weight: 700;
	}

	.id-val {
		color: var(--cyber-sky);
		font-weight: 700;
	}

	.id-sep {
		color: var(--text-muted);
	}

	.id-sesi {
		color: var(--csv-accent);
		font-weight: 700;
	}

	.merge-format-switch {
		display: inline-flex;
		align-items: center;
		gap: 0.25rem;
		padding: 0.24rem 0.35rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
	}

	.mf-label {
		font-size: 0.69rem;
		font-weight: 600;
		color: var(--text-muted);
		padding: 0 0.25rem;
	}

	.mf-btn {
		padding: 0.22rem 0.56rem;
		border-radius: 5px;
		border: 1px solid transparent;
		background: transparent;
		color: var(--text-secondary);
		font-family: var(--font-mono);
		font-size: 0.7rem;
		font-weight: 700;
		cursor: pointer;
	}

	.mf-btn.mf-active-json {
		background: var(--json-bg);
		border-color: var(--json-border);
		color: var(--json-accent);
	}

	.mf-btn.mf-active-csv {
		background: var(--csv-bg);
		border-color: var(--csv-border);
		color: var(--csv-accent);
	}

	.auto-merge-box {
		display: flex;
		flex-direction: column;
		gap: 0.45rem;
		padding: 0.62rem 0.72rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
	}

	.auto-merge-check {
		display: inline-flex;
		align-items: center;
		gap: 0.45rem;
		font-size: 0.74rem;
		font-weight: 600;
		color: var(--text-heading);
		cursor: pointer;
	}

	.auto-merge-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.35rem;
	}

	.am-label {
		font-size: 0.69rem;
		font-weight: 600;
		color: var(--text-muted);
	}

	.am-pills {
		display: inline-flex;
		gap: 0.25rem;
	}

	.am-pill {
		padding: 0.18rem 0.5rem;
		border-radius: 5px;
		border: 1px solid var(--border-dim);
		background: var(--bg-input);
		color: var(--text-secondary);
		font-family: var(--font-mono);
		font-size: 0.67rem;
		font-weight: 600;
		cursor: pointer;
	}

	.am-pill.active {
		color: #ffffff;
		border-color: transparent;
		background: linear-gradient(135deg, #0284c7, #2563eb);
	}

	.auto-merge-name-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.45rem;
	}

	.am-name-wrap {
		display: inline-flex;
		align-items: center;
		gap: 0.28rem;
		flex: 1 1 160px;
		min-width: 0;
	}

	.am-name-input {
		padding: 0.22rem 0.48rem;
		font-size: 0.7rem;
	}

	.am-ext {
		font-size: 0.69rem;
		font-weight: 700;
		color: var(--cyber-cyan);
		flex-shrink: 0;
	}

	.pum-name-row {
		font-size: 0.75rem;
		font-weight: 700;
		color: var(--text-heading);
		word-break: break-all;
	}

	.pum-rename-form {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.3rem;
	}

	.pum-rename-input {
		flex: 1 1 140px;
		padding: 0.24rem 0.48rem;
		font-size: 0.72rem;
	}

	.pum-rename-err {
		font-size: 0.68rem;
		color: var(--status-danger);
	}

	.auto-merged-inline {
		margin-top: 0.4rem;
		padding-top: 0.4rem;
		border-top: 1px dashed var(--csv-border);
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
	}

	.ami-title {
		display: flex;
		align-items: center;
		gap: 0.32rem;
		font-size: 0.72rem;
		font-weight: 700;
		color: var(--cyber-cyan);
	}

	.ami-actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
	}

	.cyber-checkbox {
		width: 14px;
		height: 14px;
		accent-color: var(--cyber-cyan);
		cursor: pointer;
		flex-shrink: 0;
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

	#inline-merged-preview {
		scroll-margin-top: 72px;
	}

	@media (min-width: 1121px) {
		.inspector-rail {
			position: sticky;
			top: 4.35rem;
		}
	}

	.btn-compact {
		padding: 0.34rem 0.62rem;
		font-size: 0.72rem;
	}

	.merge-jump-btn {
		margin-top: 0.35rem;
		width: 100%;
	}

	.post-upload-merge-card {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		padding: 0.75rem 0.82rem;
		border-radius: var(--radius-md);
		border: 1px solid var(--badge-cyan-border);
		background: var(--bg-dropzone-active);
	}

	.pum-head {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.38rem;
		font-size: 0.79rem;
		font-weight: 700;
		color: var(--text-heading);
	}

	.pum-desc {
		margin: 0;
		font-size: 0.74rem;
		color: var(--text-secondary);
		line-height: 1.42;
	}

	.pum-actions {
		display: flex;
		flex-direction: column;
		gap: 0.38rem;
	}

	.pum-actions .cyber-btn {
		width: 100%;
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

	.stat-sub {
		font-size: 0.65rem;
		color: var(--status-warn);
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
		.session-identity-cluster {
			width: 100%;
			justify-content: space-between;
		}
		.switch-cluster {
			width: 100%;
			flex-wrap: wrap;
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
