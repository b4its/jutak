<script lang="ts">
	import { getContext, tick, untrack } from 'svelte';
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import MediaOutputPreview, { type MediaPreviewItem } from '#lib/components/MediaOutputPreview.svelte';
	import PreviewProgressBar from '#lib/components/PreviewProgressBar.svelte';
	import type { ToastLevel } from '#lib/components/CyberToastStack.svelte';
	import {
		formatBytes,
		getMediaDownloadUrl,
		type FormatKind,
		type MediaEntryInfo,
		type MergeMode,
		type MergeRequest,
		type MergeResponse,
		type SessionInventoryInfo
	} from '#lib/utils/attackHelpers.ts';

	type VaultFilter = 'all' | 'csv' | 'json' | 'merged';
	type MergeScope = 'all' | 'latest' | 'session' | 'selected';

	interface Props {
		mediaEntries: MediaEntryInfo[];
		clientIp?: string;
		nextSession?: string;
		sessions?: SessionInventoryInfo[];
		desiredFormat?: FormatKind;
		csvCount: number;
		jsonCount: number;
		mergedCount: number;
		totalBytes: number;
		queuedCount?: number;
		isLoadingMedia?: boolean;
		isMerging?: boolean;
		latestUploadedPaths?: string[];
		sessionOriginalNames?: Record<string, string>;
		lastMergeResult?: MergeResponse | null;
		lastMergeSeq?: number;
		mergeError?: string | null;
		theme?: 'dark' | 'light';
		onRefreshMedia: () => void;
		onRunMerge: (req: MergeRequest) => Promise<void> | void;
		onRenameMediaFile: (relativePath: string, newName: string) => Promise<MediaEntryInfo>;
		onDeleteMediaPaths: (paths: string[]) => Promise<void> | void;
		onLoadContentToEditor: (filename: string, content: string, format: 'csv' | 'json') => void;
		onSwitchToUploader: () => void;
		onSwitchToEditor: () => void;
		onLog?: (level: string, msg: string) => void;
	}

	let {
		mediaEntries,
		clientIp = '127.0.0.1',
		nextSession = 'sesi1',
		sessions = [],
		desiredFormat = 'json',
		csvCount,
		jsonCount,
		mergedCount,
		totalBytes,
		queuedCount = 0,
		isLoadingMedia = false,
		isMerging = false,
		latestUploadedPaths = [],
		sessionOriginalNames = {},
		lastMergeResult = null,
		lastMergeSeq = 0,
		mergeError = null,
		theme = 'dark',
		onRefreshMedia,
		onRunMerge,
		onRenameMediaFile,
		onDeleteMediaPaths,
		onLoadContentToEditor,
		onSwitchToUploader,
		onSwitchToEditor,
		onLog
	}: Props = $props();

	const toastCtx = getContext<{
		push: (input: { level?: ToastLevel; title: string; message: string; durationMs?: number }) => void;
	} | undefined>('jutak-toast');

	function notify(level: ToastLevel, title: string, message: string, durationMs = 4200) {
		toastCtx?.push({ level, title, message, durationMs });
	}

	let vaultFilter: VaultFilter = $state('all');
	let vaultSessionFilter: string = $state('all');
	let searchQuery = $state('');
	let checkedPaths = $state<Record<string, boolean>>({});

	let mergeScope: MergeScope = $state('all');
	let targetSessionForMerge: string = $state('');
	let selectedMode: MergeMode = $state('all_to_json');
	let userPickedMode = $state(false);
	let lastDesiredFormat: FormatKind | null = null;
	let includeSource = $state(false);
	let deduplicate = $state(false);
	let deduplicateByLink = $state(false);
	let deduplicateDomainFarm = $state(false);
	let customOutputName = $state('');

	let customPreview: MediaPreviewItem | null = $state(null);
	let previewExpanded = $state(true);
	let previewAnchorEl: HTMLDivElement | null = $state(null);
	let lastHandledMergeSeq = -1;
	let trackedMergePath: string | null = null;
	let didAutoLoadExistingMerge = false;

	let editingVaultPath: string | null = $state(null);
	let vaultRenameInputEl: HTMLInputElement | null = $state(null);
	let vaultRenameDraft = $state('');
	let vaultRenameBusy = $state(false);
	let vaultRenameError = $state<string | null>(null);

	let sourceEntries = $derived(mediaEntries.filter((e) => e.category !== 'merged'));
	let sourceTotalCount = $derived(csvCount + jsonCount);

	let latestSet = $derived(new Set(latestUploadedPaths));
	let latestSourceEntries = $derived(
		sourceEntries.filter((e) => latestSet.has(e.relative_path))
	);

	let selectedSourcePaths = $derived(
		sourceEntries.filter((e) => checkedPaths[e.relative_path]).map((e) => e.relative_path)
	);
	let selectedVaultPaths = $derived(
		mediaEntries.filter((e) => checkedPaths[e.relative_path]).map((e) => e.relative_path)
	);

	// Prune stale selections when entries change
	$effect(() => {
		const valid = new Set(mediaEntries.map((e) => e.relative_path));
		let changed = false;
		const next: Record<string, boolean> = {};
		for (const [path, val] of Object.entries(checkedPaths)) {
			if (val && valid.has(path)) {
				next[path] = true;
			} else if (val) {
				changed = true;
			}
		}
		if (changed) {
			checkedPaths = next;
		}
	});

	// Keep targetSessionForMerge valid
	$effect(() => {
		if (sessions.length > 0 && (!targetSessionForMerge || !sessions.some((s) => s.session === targetSessionForMerge))) {
			targetSessionForMerge = sessions[0].session;
		}
	});

	// Fallback if 'latest' becomes empty
	$effect(() => {
		if (mergeScope === 'latest' && latestUploadedPaths.length === 0) {
			mergeScope = 'all';
		}
		if (mergeScope === 'session' && sessions.length === 0) {
			mergeScope = 'all';
		}
	});

	let effectiveScopeCounts = $derived.by(() => {
		if (mergeScope === 'latest') {
			let c = 0;
			let j = 0;
			for (const entry of latestSourceEntries) {
				if (entry.file_type === 'csv') c++;
				else if (entry.file_type === 'json') j++;
			}
			return { csv: c, json: j, total: c + j };
		}
		if (mergeScope === 'session' && targetSessionForMerge) {
			let c = 0;
			let j = 0;
			for (const entry of sourceEntries) {
				if (entry.session === targetSessionForMerge) {
					if (entry.file_type === 'csv') c++;
					else if (entry.file_type === 'json') j++;
				}
			}
			return { csv: c, json: j, total: c + j };
		}
		if (mergeScope === 'selected') {
			let c = 0;
			let j = 0;
			for (const p of selectedSourcePaths) {
				if (p.endsWith('.csv')) c++;
				else if (p.endsWith('.json')) j++;
			}
			return { csv: c, json: j, total: c + j };
		}
		return { csv: csvCount, json: jsonCount, total: csvCount + jsonCount };
	});

	// Follow desiredFormat (CSV or JSON) for unified all-file merging unless user manually picked a narrow mode
	$effect(() => {
		if (desiredFormat !== lastDesiredFormat) {
			lastDesiredFormat = desiredFormat;
			userPickedMode = false;
		}
		if (!userPickedMode) {
			selectedMode = desiredFormat === 'csv' ? 'all_to_csv' : 'all_to_json';
		} else {
			const { csv, json } = effectiveScopeCounts;
			if (selectedMode === 'csv' && csv === 0) {
				selectedMode = desiredFormat === 'csv' ? 'all_to_csv' : 'all_to_json';
			} else if (selectedMode === 'json' && json === 0) {
				selectedMode = desiredFormat === 'csv' ? 'all_to_csv' : 'all_to_json';
			}
		}
	});

	// Automatically display preview when a new merge finishes, and sync in-place renames
	// without reading customPreview reactively (so previewing older Vault items is never clobbered).
	$effect(() => {
		const currentMerge = lastMergeResult;
		const seq = lastMergeSeq;
		if (!currentMerge) {
			trackedMergePath = null;
			return;
		}

		const nextPath = currentMerge.stored_file.relative_path;
		const isNewMerge = seq !== lastHandledMergeSeq || trackedMergePath === null;
		if (isNewMerge) {
			lastHandledMergeSeq = seq;
			trackedMergePath = nextPath;
			didAutoLoadExistingMerge = true;
			previewExpanded = true;
			customPreview = {
				relativePath: nextPath,
				filename: currentMerge.stored_file.original_name,
				fileType: currentMerge.output_format,
				size: currentMerge.stored_file.bytes,
				content: currentMerge.preview_text,
				truncated: currentMerge.preview_truncated,
				recordCount: currentMerge.record_count,
				fieldCount: currentMerge.field_count,
				mergedFileCount: currentMerge.merged_file_count,
				skippedCount: currentMerge.skipped_count,
				skippedFiles: currentMerge.skipped_files,
				durationMs: currentMerge.duration_ms,
				isMergedOutput: true,
				linkAudit: currentMerge.link_audit
			};
			return;
		}

		if (nextPath !== trackedMergePath) {
			const prevPath = trackedMergePath;
			trackedMergePath = nextPath;
			const activePreview = untrack(() => customPreview);
			if (activePreview && activePreview.relativePath === prevPath) {
				customPreview = {
					...activePreview,
					relativePath: nextPath,
					filename: currentMerge.stored_file.original_name
				};
			}
		}
	});

	// On initial load / page refresh without an active in-memory merge result,
	// auto-preview the latest persisted merged file from media/ if one exists.
	$effect(() => {
		if (didAutoLoadExistingMerge || lastMergeResult) return;
		if (untrack(() => customPreview)) {
			didAutoLoadExistingMerge = true;
			return;
		}
		const latestMerged = mediaEntries.find((entry) => entry.category === 'merged');
		if (latestMerged) {
			didAutoLoadExistingMerge = true;
			void loadPreviewEntry(latestMerged, false);
		}
	});

	let modeTargetCount = $derived.by(() => {
		const { csv, json, total } = effectiveScopeCounts;
		if (selectedMode === 'csv') return csv;
		if (selectedMode === 'json') return json;
		return total;
	});

	let filteredEntries = $derived.by(() => {
		const q = searchQuery.trim().toLowerCase();
		return mediaEntries.filter((entry) => {
			if (vaultSessionFilter !== 'all' && entry.session !== vaultSessionFilter) {
				return false;
			}
			if (vaultFilter === 'csv' && (entry.category === 'merged' || entry.file_type !== 'csv')) {
				return false;
			}
			if (vaultFilter === 'json' && (entry.category === 'merged' || entry.file_type !== 'json')) {
				return false;
			}
			if (vaultFilter === 'merged' && entry.category !== 'merged') {
				return false;
			}
			if (!q) return true;
			const orig = (sessionOriginalNames[entry.relative_path] ?? '').toLowerCase();
			return (
				entry.filename.toLowerCase().includes(q) ||
				entry.relative_path.toLowerCase().includes(q) ||
				entry.client_ip.toLowerCase().includes(q) ||
				entry.session.toLowerCase().includes(q) ||
				orig.includes(q)
			);
		});
	});

	let allFilteredChecked = $derived(
		filteredEntries.length > 0 &&
			filteredEntries.every((e) => Boolean(checkedPaths[e.relative_path]))
	);

	function pickMode(mode: MergeMode) {
		userPickedMode = true;
		selectedMode = mode;
	}

	function toggleSelectAllFiltered() {
		const next = { ...checkedPaths };
		if (allFilteredChecked) {
			for (const e of filteredEntries) {
				delete next[e.relative_path];
			}
		} else {
			for (const e of filteredEntries) {
				next[e.relative_path] = true;
			}
		}
		checkedPaths = next;
	}

	function toggleRowChecked(path: string) {
		const next = { ...checkedPaths };
		if (next[path]) {
			delete next[path];
		} else {
			next[path] = true;
		}
		checkedPaths = next;
	}

	async function rerunMergeUnique(withDomainFarm: boolean) {
		deduplicateByLink = true;
		deduplicateDomainFarm = withDomainFarm;
		await executeMerge();
	}

	async function executeMerge() {
		if (isMerging || modeTargetCount === 0) return;

		let paths: string[] | undefined;
		let scope: 'ip' | 'session' | 'all' = 'all';
		let sessionParam: string | undefined;
		let targetClientIp: string | undefined;

		if (mergeScope === 'latest') {
			scope = 'ip';
			paths = latestSourceEntries
				.filter((entry) => {
					if (selectedMode === 'csv') return entry.file_type === 'csv';
					if (selectedMode === 'json') return entry.file_type === 'json';
					return entry.file_type === 'csv' || entry.file_type === 'json';
				})
				.map((entry) => entry.relative_path);
			sessionParam = latestSourceEntries[0]?.session ?? sessions[0]?.session;
		} else if (mergeScope === 'session' && targetSessionForMerge) {
			scope = 'session';
			sessionParam = targetSessionForMerge;
			targetClientIp = sessions.find((s) => s.session === targetSessionForMerge)?.client_ip;
		} else if (mergeScope === 'selected') {
			scope = 'all';
			paths = selectedSourcePaths.filter((p) => {
				if (selectedMode === 'csv') return p.endsWith('.csv');
				if (selectedMode === 'json') return p.endsWith('.json');
				return p.endsWith('.csv') || p.endsWith('.json');
			});
		}

		await onRunMerge({
			mode: selectedMode,
			paths,
			scope,
			session: sessionParam,
			client_ip: targetClientIp,
			output_name: customOutputName.trim() || undefined,
			include_source: includeSource,
			deduplicate,
			deduplicate_by_link: deduplicateByLink,
			deduplicate_domain_farm: deduplicateDomainFarm,
			skip_invalid: true,
			pretty_json: true
		});
	}

	async function loadPreviewEntry(entry: MediaEntryInfo, scrollIntoView = true) {
		const targetType = entry.file_type === 'csv' ? 'csv' : 'json';
		const displayName = sessionOriginalNames[entry.relative_path] || entry.filename;
		previewExpanded = true;
		if (customPreview?.relativePath !== entry.relative_path) {
			customPreview = {
				relativePath: entry.relative_path,
				filename: displayName,
				fileType: targetType,
				size: entry.size,
				content: '',
				truncated: entry.size > 0,
				isMergedOutput: entry.category === 'merged'
			};
			onLog?.('FILE', `Previewing uploaded media/${entry.relative_path}`);
		}
		if (scrollIntoView) {
			await tick();
			previewAnchorEl?.scrollIntoView({ behavior: 'smooth', block: 'start' });
		}
	}

	async function handlePreviewEntry(entry: MediaEntryInfo) {
		await loadPreviewEntry(entry, true);
	}

	async function handleRenameFromPreview(oldPath: string, newName: string) {
		const updated = await onRenameMediaFile(oldPath, newName);
		if (customPreview?.relativePath === oldPath) {
			customPreview = {
				...customPreview,
				relativePath: updated.relative_path,
				filename: updated.filename
			};
		}
	}

	function stripKnownExt(name: string): string {
		const lower = name.toLowerCase();
		if (lower.endsWith('.csv')) return name.slice(0, -4);
		if (lower.endsWith('.json')) return name.slice(0, -5);
		return name;
	}

	async function startVaultRename(entry: MediaEntryInfo, displayName: string) {
		editingVaultPath = entry.relative_path;
		vaultRenameDraft = stripKnownExt(displayName);
		vaultRenameError = null;
		await tick();
		vaultRenameInputEl?.focus();
		vaultRenameInputEl?.select();
	}

	function cancelVaultRename() {
		editingVaultPath = null;
		vaultRenameError = null;
	}

	async function submitVaultRename(oldPath: string) {
		if (vaultRenameBusy) return;
		const trimmed = vaultRenameDraft.trim();
		if (!trimmed) {
			vaultRenameError = 'Filename cannot be empty.';
			return;
		}
		vaultRenameBusy = true;
		vaultRenameError = null;
		try {
			const updated = await onRenameMediaFile(oldPath, trimmed);
			if (checkedPaths[oldPath]) {
				const next = { ...checkedPaths };
				delete next[oldPath];
				next[updated.relative_path] = true;
				checkedPaths = next;
			}
			if (customPreview?.relativePath === oldPath) {
				customPreview = {
					...customPreview,
					relativePath: updated.relative_path,
					filename: updated.filename
				};
			}
			editingVaultPath = null;
		} catch (err) {
			vaultRenameError = err instanceof Error ? err.message : 'Rename failed';
		} finally {
			vaultRenameBusy = false;
		}
	}

	function handleOpenPreviewInEditor(filename: string, content: string, fileType: 'csv' | 'json') {
		onLoadContentToEditor(filename, content, fileType);
	}

	async function handleDeleteChecked() {
		if (selectedVaultPaths.length === 0) return;
		const targets = [...selectedVaultPaths];
		checkedPaths = {};
		if (editingVaultPath && targets.includes(editingVaultPath)) {
			editingVaultPath = null;
			vaultRenameError = null;
		}
		if (customPreview && targets.includes(customPreview.relativePath)) {
			customPreview = null;
		}
		await onDeleteMediaPaths(targets);
	}

	async function handleDeleteSingle(relPath: string) {
		const next = { ...checkedPaths };
		delete next[relPath];
		checkedPaths = next;
		if (editingVaultPath === relPath) {
			editingVaultPath = null;
			vaultRenameError = null;
		}
		if (customPreview?.relativePath === relPath) {
			customPreview = null;
		}
		await onDeleteMediaPaths([relPath]);
	}

	function formatRelativeTime(ms: number): string {
		if (!ms) return '';
		const diffSec = Math.max(0, Math.floor((Date.now() - ms) / 1000));
		if (diffSec < 60) return 'just now';
		if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m ago`;
		if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h ago`;
		return new Date(ms).toLocaleDateString();
	}
</script>

<div class="merge-studio">
	<!-- PANEL 1: MERGE CONFIGURATOR (ONLY UNLOCKED AFTER UPLOAD) -->
	<section class="cyber-panel" aria-labelledby="merge-studio-heading">
		<header class="cyber-panel-header">
			<div class="header-left">
				<div class="terminal-label" id="merge-studio-heading">
					<CyberIcon name="layers" size={16} />
					<span>Uploaded Dataset Merger</span>
				</div>
				<span
					class="cyber-badge"
					class:cyber-badge-csv={sourceTotalCount > 0}
					class:cyber-badge-cyan={sourceTotalCount === 0}
				>
					{sourceTotalCount > 0 ? `${sourceTotalCount} Uploaded Ready` : 'Awaiting Upload'}
				</span>
				<span class="cyber-badge mono" title={`Client IP folder: media/${clientIp}/`}>
					IP: {clientIp} · Next: {nextSession}
				</span>
			</div>

			<div class="header-actions">
				<button
					type="button"
					class="cyber-btn cyber-btn-ghost btn-compact"
					onclick={onRefreshMedia}
					disabled={isLoadingMedia}
					title="Refresh uploaded files from media/"
				>
					<CyberIcon name="refresh" size={13} />
					<span>{isLoadingMedia ? 'Syncing...' : 'Sync media/'}</span>
				</button>
			</div>
		</header>

		<div class="merge-body">
			{#if sourceTotalCount === 0}
				<div class="locked-state">
					<div class="locked-icon" aria-hidden="true">
						<CyberIcon name="lock" size={22} />
					</div>
					<div class="locked-copy">
						<h2 class="locked-title">Upload CSV or JSON Files First to Unlock Merging</h2>
						<p class="locked-desc">
							Combining CSV or JSON results into one unified file runs on datasets uploaded into <code>media/{clientIp}/sesi1/</code>, <code>sesi2/</code>, ...
						</p>
						{#if queuedCount > 0}
							<div class="queued-callout mono">
								Notice: {queuedCount} file(s) currently queued in File Uploader — click "Upload to media/" first.
							</div>
						{/if}
						<div class="locked-actions">
							<button type="button" class="cyber-btn cyber-btn-primary" onclick={onSwitchToUploader}>
								<CyberIcon name="upload" size={14} />
								<span>Go to File Uploader</span>
							</button>
							<button type="button" class="cyber-btn" onclick={onSwitchToEditor}>
								<CyberIcon name="code" size={14} />
								<span>Author in Text Editor</span>
							</button>
						</div>
					</div>
				</div>
			{:else}
				<!-- Scope Bar -->
				<div class="config-block">
					<div class="block-label">
						<span>1. Uploaded Source Scope</span>
						<span class="mono scope-summary">
							{effectiveScopeCounts.csv} CSV · {effectiveScopeCounts.json} JSON in scope
						</span>
					</div>

					<div class="scope-pills" role="group" aria-label="Source files scope">
						<button
							type="button"
							class="scope-pill"
							class:active={mergeScope === 'all'}
							onclick={() => (mergeScope = 'all')}
						>
							<span>All Uploaded ({sourceTotalCount})</span>
						</button>
						<button
							type="button"
							class="scope-pill"
							class:active={mergeScope === 'latest'}
							disabled={latestSourceEntries.length === 0}
							onclick={() => (mergeScope = 'latest')}
							title={latestSourceEntries.length === 0
								? 'Upload a batch in this session to target only the latest batch'
								: 'Merge only files from your latest upload batch'}
						>
							<span>Latest Batch ({latestSourceEntries.length})</span>
						</button>
						{#if sessions.length > 0}
							<button
								type="button"
								class="scope-pill"
								class:active={mergeScope === 'session'}
								onclick={() => (mergeScope = 'session')}
							>
								<span>By Session ({targetSessionForMerge || sessions[0].session})</span>
							</button>
						{/if}
						<button
							type="button"
							class="scope-pill"
							class:active={mergeScope === 'selected'}
							onclick={() => (mergeScope = 'selected')}
						>
							<span>Custom Checked ({selectedSourcePaths.length})</span>
						</button>
					</div>

					{#if mergeScope === 'session' && sessions.length > 0}
						<div class="session-pick-pills" role="group" aria-label="Pick upload session">
							{#each sessions as sess (`${sess.client_ip}-${sess.session}`)}
								<button
									type="button"
									class="sesi-chip mono"
									class:active={targetSessionForMerge === sess.session}
									onclick={() => (targetSessionForMerge = sess.session)}
								>
									{sess.session} ({sess.csv_count + sess.json_count})
								</button>
							{/each}
						</div>
					{/if}

					{#if mergeScope === 'selected' && selectedSourcePaths.length === 0}
						<p class="scope-hint">
							Check 1 or more uploaded CSV/JSON source files in the <strong>Uploaded Media Vault</strong> below to merge only those files.
						</p>
					{/if}
				</div>

				<!-- Merge Output Mode Cards -->
				<div class="config-block">
					<div class="block-label">
						<span>2. Unified Output Format (Supports Mixed CSV + JSON)</span>
						<span class="mono scope-summary">Saved to media/{clientIp}/sesiN/merged/</span>
					</div>

					<div class="mode-grid" role="radiogroup" aria-label="Merge output mode">
						<button
							type="button"
							role="radio"
							aria-checked={selectedMode === 'all_to_json'}
							class="mode-card"
							class:mode-active={selectedMode === 'all_to_json'}
							disabled={effectiveScopeCounts.total === 0}
							onclick={() => pickMode('all_to_json')}
						>
							<div class="mode-top">
								<span class="cyber-badge cyber-badge-json">UNIFY -&gt; .JSON</span>
								<span class="mono mode-count">{effectiveScopeCounts.total} file(s)</span>
							</div>
							<div class="mode-title">Unify All (CSV + JSON) -&gt; 1 JSON</div>
							<div class="mode-sub">Combines every uploaded CSV &amp; JSON file into 1 unified JSON array.</div>
						</button>

						<button
							type="button"
							role="radio"
							aria-checked={selectedMode === 'all_to_csv'}
							class="mode-card"
							class:mode-active={selectedMode === 'all_to_csv'}
							disabled={effectiveScopeCounts.total === 0}
							onclick={() => pickMode('all_to_csv')}
						>
							<div class="mode-top">
								<span class="cyber-badge cyber-badge-csv">UNIFY -&gt; .CSV</span>
								<span class="mono mode-count">{effectiveScopeCounts.total} file(s)</span>
							</div>
							<div class="mode-title">Unify All (CSV + JSON) -&gt; 1 CSV</div>
							<div class="mode-sub">Normalizes every uploaded CSV &amp; JSON file into 1 unified CSV table.</div>
						</button>

						<button
							type="button"
							role="radio"
							aria-checked={selectedMode === 'csv'}
							class="mode-card"
							class:mode-active={selectedMode === 'csv'}
							disabled={effectiveScopeCounts.csv === 0}
							onclick={() => pickMode('csv')}
						>
							<div class="mode-top">
								<span class="cyber-badge cyber-badge-csv">CSV ONLY -&gt; .CSV</span>
								<span class="mono mode-count">{effectiveScopeCounts.csv} file(s)</span>
							</div>
							<div class="mode-title">Merge CSV Only</div>
							<div class="mode-sub">Aligns headers across uploaded CSVs into 1 unified CSV sheet.</div>
						</button>

						<button
							type="button"
							role="radio"
							aria-checked={selectedMode === 'json'}
							class="mode-card"
							class:mode-active={selectedMode === 'json'}
							disabled={effectiveScopeCounts.json === 0}
							onclick={() => pickMode('json')}
						>
							<div class="mode-top">
								<span class="cyber-badge cyber-badge-json">JSON ONLY -&gt; .JSON</span>
								<span class="mono mode-count">{effectiveScopeCounts.json} file(s)</span>
							</div>
							<div class="mode-title">Merge JSON Only</div>
							<div class="mode-sub">Combines uploaded JSON arrays &amp; objects into 1 JSON array.</div>
						</button>
					</div>
				</div>

				<!-- Options, Output Name & Execute -->
				<div class="execute-bar">
					<div class="execute-left">
						<div class="merge-options">
							<label class="opt-check">
								<input type="checkbox" class="cyber-checkbox" bind:checked={deduplicate} />
								<span>Deduplicate identical records</span>
							</label>
							<label class="opt-check" title="Buang link duplikat berdasar bentuk_catat (hapus http/https, www., lowercase domain, query, fragment, trailing slash; path peka huruf besar-kecil)">
								<input type="checkbox" class="cyber-checkbox" bind:checked={deduplicateByLink} />
								<span>Deduplicate by link (<code>bentuk_catat</code>)</span>
							</label>
							<label class="opt-check" title="Aturan Domain Farm PDF Hackathon 303: subdomain dari domain terdaftar yang sama (mis. a.slot123.xyz & b.slot123.xyz) dihitung satu kali">
								<input type="checkbox" class="cyber-checkbox" bind:checked={deduplicateDomainFarm} />
								<span>Deduplicate Domain Farm (apex)</span>
							</label>
							<label class="opt-check">
								<input type="checkbox" class="cyber-checkbox" bind:checked={includeSource} />
								<span>Include <code>_source_file</code> field</span>
							</label>
						</div>

						<label class="output-name-field">
							<span class="opt-label mono">Output Filename:</span>
							<div class="output-name-wrap">
								<input
									type="text"
									class="cyber-input output-name-input mono"
									bind:value={customOutputName}
									placeholder="auto sha256 (or type custom name)"
									aria-label="Custom merged output filename"
								/>
								<span class="output-ext-tag mono">
									.{selectedMode === 'csv' || selectedMode === 'all_to_csv' ? 'csv' : 'json'}
								</span>
							</div>
						</label>
					</div>

					<button
						id="execute-merge-btn"
						type="button"
						class="cyber-btn cyber-btn-primary merge-cta"
						disabled={isMerging || modeTargetCount === 0}
						onclick={executeMerge}
					>
						<CyberIcon name="layers" size={15} />
						<span>
							{#if isMerging}
								Merging {modeTargetCount} Uploaded File(s)...
							{:else}
								Merge {modeTargetCount} Uploaded File(s) -> 1 {selectedMode === 'csv' || selectedMode === 'all_to_csv' ? 'CSV' : 'JSON'}
							{/if}
						</span>
					</button>
				</div>

				{#if isMerging}
					<PreviewProgressBar
						mode="loading"
						indeterminate={true}
						title={`Merging ${modeTargetCount} uploaded file(s) -> 1 .${selectedMode === 'csv' || selectedMode === 'all_to_csv' ? 'CSV' : 'JSON'}...`}
						detail="Combining all records and aligning schemas on Rust backend"
					/>
				{/if}

				{#if lastMergeResult?.link_audit}
					{@const la = lastMergeResult.link_audit}
					<div class="link-audit-summary-bar" role="status">
						<div class="las-left mono">
							<span class="las-title">Audit Hasil Merge (bentuk_catat &amp; Domain Farm):</span>
							<span><strong>{la.unique_links}</strong> link unik</span>
							<span>·</span>
							<span><strong>{la.unique_registered_domains ?? la.unique_links}</strong> apex domain unik</span>
							<span>·</span>
							<span class:las-warn={la.duplicate_rows_found > 0}>
								<strong>{la.duplicate_rows_found}</strong> duplikat <code>bentuk_catat</code> ({la.duplicate_links_removed} dibuang)
							</span>
							{#if (la.domain_farm_duplicates_found ?? 0) > 0 || la.invalid_rule_rows > 0}
								<span>·</span>
								<span>{la.domain_farm_duplicates_found ?? 0} klaster domain farm · {la.invalid_rule_rows} langgar aturan sah</span>
							{/if}
						</div>
						<div class="las-actions">
							{#if la.duplicate_rows_found > 0}
								<button
									type="button"
									class="cyber-btn cyber-btn-primary btn-compact"
									disabled={isMerging}
									onclick={() => void rerunMergeUnique(false)}
								>
									Re-Merge Unik (bentuk_catat)
								</button>
								<button
									type="button"
									class="cyber-btn btn-compact"
									disabled={isMerging}
									onclick={() => void rerunMergeUnique(true)}
								>
									Re-Merge Unik + Domain Farm
								</button>
							{/if}
							<a
								href={`/playbook?media=${encodeURIComponent(lastMergeResult.stored_file.relative_path)}`}
								class="cyber-btn btn-compact"
							>
								Ekstrak di Playbook 303 -&gt;
							</a>
						</div>
					</div>
				{/if}

				{#if mergeError}
					<div class="error-banner" role="alert">
						<CyberIcon name="alert" size={15} />
						<span>{mergeError}</span>
					</div>
				{/if}
			{/if}
		</div>
	</section>

	<!-- PANEL 2: UNIFIED OUTPUT & FILE PREVIEW STAGE -->
	{#if customPreview}
		<div class="preview-anchor" id="vault-output-preview" bind:this={previewAnchorEl}>
			<MediaOutputPreview
				item={customPreview}
				bind:expanded={previewExpanded}
				{theme}
				onRename={handleRenameFromPreview}
				onOpenInEditor={handleOpenPreviewInEditor}
				{onLog}
			/>
		</div>
	{/if}

	<!-- PANEL 3: SERVER MEDIA VAULT (media/csv, media/json, media/merged) -->
	<section class="cyber-panel" aria-labelledby="vault-heading">
		<header class="cyber-panel-header">
			<div class="header-left">
				<div class="terminal-label" id="vault-heading">
					<CyberIcon name="database" size={16} />
					<span>Uploaded Media Vault</span>
				</div>
				<span class="cyber-badge">{mediaEntries.length} Files · {formatBytes(totalBytes)}</span>
			</div>

			<div class="vault-filter-tabs" role="tablist" aria-label="Filter media directory">
				<button
					type="button"
					role="tab"
					aria-selected={vaultFilter === 'all'}
					class="vtab"
					class:active={vaultFilter === 'all'}
					onclick={() => (vaultFilter = 'all')}
				>
					All ({mediaEntries.length})
				</button>
				<button
					type="button"
					role="tab"
					aria-selected={vaultFilter === 'csv'}
					class="vtab"
					class:active={vaultFilter === 'csv'}
					onclick={() => (vaultFilter = 'csv')}
				>
					CSV ({csvCount})
				</button>
				<button
					type="button"
					role="tab"
					aria-selected={vaultFilter === 'json'}
					class="vtab"
					class:active={vaultFilter === 'json'}
					onclick={() => (vaultFilter = 'json')}
				>
					JSON ({jsonCount})
				</button>
				<button
					type="button"
					role="tab"
					aria-selected={vaultFilter === 'merged'}
					class="vtab"
					class:active={vaultFilter === 'merged'}
					onclick={() => (vaultFilter = 'merged')}
				>
					Merged ({mergedCount})
				</button>
			</div>
		</header>

		<div class="vault-body">
			{#if mediaEntries.length > 0}
				<div class="vault-controls">
					<div class="search-wrap">
						<span class="search-icon" aria-hidden="true">
							<CyberIcon name="search" size={13} />
						</span>
						<input
							type="search"
							class="cyber-input search-input"
							bind:value={searchQuery}
							placeholder="Search uploaded files by name, hash, or folder..."
							aria-label="Search uploaded media files"
						/>
					</div>

					<div class="vault-bulk">
						<label class="select-all mono">
							<input
								type="checkbox"
								class="cyber-checkbox"
								checked={allFilteredChecked}
								onchange={toggleSelectAllFiltered}
							/>
							<span>{allFilteredChecked ? 'DESELECT' : 'SELECT ALL'}</span>
						</label>

						{#if selectedVaultPaths.length > 0}
							{#if selectedSourcePaths.length > 0}
								<button
									type="button"
									class="cyber-btn cyber-btn-primary btn-compact"
									onclick={() => (mergeScope = 'selected')}
								>
									<CyberIcon name="layers" size={13} />
									<span>Use {selectedSourcePaths.length} in Merge</span>
								</button>
							{/if}
							<button
								type="button"
								class="cyber-btn cyber-btn-danger btn-compact"
								onclick={handleDeleteChecked}
							>
								<CyberIcon name="trash" size={13} />
								<span>Delete ({selectedVaultPaths.length})</span>
							</button>
						{/if}
					</div>
				</div>

				{#if sessions.length > 0}
					<div class="session-filter-row" role="group" aria-label="Filter vault by session">
						<span class="sesi-filter-label mono">SESSION:</span>
						<button
							type="button"
							class="sesi-chip mono"
							class:active={vaultSessionFilter === 'all'}
							onclick={() => (vaultSessionFilter = 'all')}
						>
							All ({sessions.length})
						</button>
						{#each sessions as sess (`vault-${sess.client_ip}-${sess.session}`)}
							<button
								type="button"
								class="sesi-chip mono"
								class:active={vaultSessionFilter === sess.session}
								onclick={() => (vaultSessionFilter = sess.session)}
							>
								{sess.session} ({sess.csv_count + sess.json_count + sess.merged_count})
							</button>
						{/each}
					</div>
				{/if}

				{#if filteredEntries.length === 0}
					<div class="empty-vault mono">No uploaded files match your active filter.</div>
				{:else}
					<ul class="vault-list" aria-label="Server media files">
						{#each filteredEntries as entry (entry.relative_path)}
							{@const originalName = sessionOriginalNames[entry.relative_path]}
							{@const isMerged = entry.category === 'merged'}
							{@const isChecked = Boolean(checkedPaths[entry.relative_path])}
							{@const isActivePreview = customPreview?.relativePath === entry.relative_path}
							<li
								class="vault-row"
								class:vault-row-checked={isChecked}
								class:vault-row-active={isActivePreview}
							>
								<label class="vault-main">
									<input
										type="checkbox"
										class="cyber-checkbox"
										checked={isChecked}
										onchange={() => toggleRowChecked(entry.relative_path)}
									/>
									<span
										class="ext-pill mono"
										class:ext-csv={entry.file_type === 'csv'}
										class:ext-json={entry.file_type === 'json'}
									>
										{entry.file_type.toUpperCase()}
									</span>
									<span class="cat-pill cat-sesi mono">{entry.session}</span>
									{#if isMerged}
										<span class="cat-pill cat-merged mono">MERGED</span>
									{:else if latestSet.has(entry.relative_path)}
										<span class="cat-pill cat-new mono">LATEST</span>
									{/if}
									<div class="vault-info">
										<div class="vault-name mono" title={entry.relative_path}>
											{originalName || entry.filename}
										</div>
										<div class="vault-meta mono">
											<span>{entry.client_ip}</span>
											<span>·</span>
											<span>media/{entry.relative_path}</span>
											<span>·</span>
											<span>{formatBytes(entry.size)}</span>
											{#if entry.modified_ms > 0}
												<span>·</span>
												<span>{formatRelativeTime(entry.modified_ms)}</span>
											{/if}
										</div>
									</div>
								</label>

								<div class="vault-actions">
									{#if editingVaultPath === entry.relative_path}
										<div class="vault-rename-form">
											<input
												bind:this={vaultRenameInputEl}
												type="text"
												class="cyber-input vault-rename-input mono"
												bind:value={vaultRenameDraft}
												onkeydown={(e) => {
													if (e.key === 'Enter') {
														e.preventDefault();
														void submitVaultRename(entry.relative_path);
													} else if (e.key === 'Escape') {
														e.preventDefault();
														cancelVaultRename();
													}
												}}
												disabled={vaultRenameBusy}
												aria-label={`New name for ${entry.filename}`}
											/>
											<span class="output-ext-tag mono">.{entry.file_type}</span>
											<button
												type="button"
												class="cyber-btn cyber-btn-primary btn-compact"
												disabled={vaultRenameBusy}
												onclick={() => submitVaultRename(entry.relative_path)}
											>
												<CyberIcon name="check" size={13} />
												<span>{vaultRenameBusy ? 'Saving...' : 'Save'}</span>
											</button>
											<button
												type="button"
												class="cyber-btn cyber-btn-ghost btn-compact"
												disabled={vaultRenameBusy}
												onclick={cancelVaultRename}
											>
												<CyberIcon name="x" size={13} />
											</button>
										</div>
										{#if vaultRenameError}
											<span class="vault-rename-err mono" role="alert">{vaultRenameError}</span>
										{/if}
									{:else}
										<button
											type="button"
											class="cyber-btn btn-compact"
											class:cyber-btn-primary={isActivePreview}
											onclick={() => handlePreviewEntry(entry)}
										>
											<CyberIcon name="eye" size={13} />
											<span>{isActivePreview ? 'Viewing' : 'Preview'}</span>
										</button>
										<button
											type="button"
											class="cyber-btn cyber-btn-ghost btn-compact"
											onclick={() => startVaultRename(entry, originalName || entry.filename)}
											title={`Rename ${entry.filename}`}
										>
											<CyberIcon name="edit" size={13} />
											<span>Rename</span>
										</button>
										<a
											href={getMediaDownloadUrl(entry.relative_path, originalName || entry.filename)}
											download={originalName || entry.filename}
											class="cyber-btn cyber-btn-ghost btn-compact"
											title={`Download ${entry.relative_path}`}
										>
											<CyberIcon name="download" size={13} />
											<span>Download</span>
										</a>
										<button
											type="button"
											class="cyber-btn cyber-btn-danger btn-icon"
											onclick={() => handleDeleteSingle(entry.relative_path)}
											aria-label={`Delete ${entry.relative_path}`}
											title={`Delete media/${entry.relative_path}`}
										>
											<CyberIcon name="trash" size={13} />
										</button>
									{/if}
								</div>
							</li>
						{/each}
					</ul>
				{/if}
			{:else}
				<div class="empty-vault mono">
					<span>media/{clientIp}/ currently has no uploaded files in sesi1, sesi2, ...</span>
				</div>
			{/if}
		</div>
	</section>
</div>

<style>
	.merge-studio {
		display: flex;
		flex-direction: column;
		gap: 0.95rem;
	}

	.preview-anchor {
		scroll-margin-top: 72px;
	}

	.header-left,
	.header-actions {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.48rem;
	}

	.btn-compact {
		padding: 0.3rem 0.6rem;
		font-size: 0.71rem;
	}

	.btn-icon {
		padding: 0.3rem 0.45rem;
	}

	.merge-body {
		padding: 1rem;
		display: flex;
		flex-direction: column;
		gap: 0.95rem;
	}

	.locked-state {
		display: flex;
		align-items: flex-start;
		gap: 1rem;
		padding: 1.25rem;
		border-radius: var(--radius-md);
		border: 1px dashed var(--border-mid);
		background: var(--bg-subpanel);
	}

	.locked-icon {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 46px;
		height: 46px;
		border-radius: 12px;
		background: var(--notice-bg);
		border: 1px solid var(--notice-border);
		color: var(--status-warn);
		flex-shrink: 0;
	}

	.locked-copy {
		display: flex;
		flex-direction: column;
		gap: 0.55rem;
		min-width: 0;
	}

	.locked-title {
		margin: 0;
		font-size: 0.98rem;
		font-weight: 700;
		color: var(--text-heading);
	}

	.locked-desc {
		margin: 0;
		font-size: 0.82rem;
		color: var(--text-secondary);
		line-height: 1.5;
	}

	.locked-desc code {
		font-family: var(--font-mono);
		font-size: 0.76rem;
		color: var(--cyber-sky);
	}

	.queued-callout {
		padding: 0.48rem 0.72rem;
		border-radius: var(--radius-sm);
		background: var(--notice-bg);
		border: 1px solid var(--notice-border);
		color: var(--notice-text);
		font-size: 0.74rem;
	}

	.locked-actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		padding-top: 0.25rem;
	}

	.config-block {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
	}

	.block-label {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.4rem;
		font-size: 0.77rem;
		font-weight: 700;
		color: var(--text-heading);
	}

	.scope-summary {
		font-size: 0.7rem;
		font-weight: 600;
		color: var(--text-muted);
	}

	.scope-pills {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.scope-pill {
		display: inline-flex;
		align-items: center;
		padding: 0.36rem 0.72rem;
		border-radius: 999px;
		border: 1px solid var(--border-mid);
		background: var(--btn-bg);
		color: var(--text-secondary);
		font-family: var(--font-sans);
		font-size: 0.75rem;
		font-weight: 600;
		cursor: pointer;
		transition: all 130ms ease;
	}

	.scope-pill:hover:not(:disabled) {
		border-color: var(--cyber-sky);
		color: var(--text-heading);
	}

	.scope-pill.active {
		color: #ffffff;
		border-color: transparent;
		background: linear-gradient(135deg, #0284c7, #2563eb);
		box-shadow: 0 2px 10px rgba(37, 99, 235, 0.25);
	}

	.scope-pill:disabled {
		opacity: 0.45;
		cursor: not-allowed;
	}

	.scope-hint {
		margin: 0;
		font-size: 0.76rem;
		color: var(--status-warn);
	}

	.mode-grid {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.6rem;
	}

	.mode-card {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		text-align: left;
		gap: 0.32rem;
		padding: 0.78rem 0.85rem;
		border-radius: var(--radius-md);
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
		color: var(--text-primary);
		cursor: pointer;
		transition: border-color 140ms ease, background-color 140ms ease, box-shadow 140ms ease;
	}

	.mode-card:hover:not(:disabled) {
		border-color: var(--cyber-sky);
		background: var(--bg-hover);
	}

	.mode-card.mode-active {
		border-color: var(--cyber-cyan);
		background: var(--bg-dropzone-active);
		box-shadow: var(--shadow-glow);
	}

	.mode-card:disabled {
		opacity: 0.42;
		cursor: not-allowed;
	}

	.mode-top {
		width: 100%;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.4rem;
	}

	.mode-count {
		font-size: 0.69rem;
		color: var(--text-muted);
	}

	.mode-title {
		font-size: 0.84rem;
		font-weight: 700;
		color: var(--text-heading);
	}

	.mode-sub {
		font-size: 0.74rem;
		color: var(--text-secondary);
		line-height: 1.4;
	}

	.execute-bar {
		display: flex;
		align-items: flex-end;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.75rem 1rem;
		padding-top: 0.75rem;
		border-top: 1px solid var(--border-subtle);
	}

	.execute-left {
		display: flex;
		flex-direction: column;
		gap: 0.55rem;
		flex: 1 1 340px;
		min-width: 0;
	}

	.output-name-field {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.45rem;
	}

	.opt-label {
		font-size: 0.71rem;
		font-weight: 700;
		color: var(--text-secondary);
	}

	.output-name-wrap {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		flex: 1 1 210px;
		max-width: 340px;
	}

	.output-name-input {
		padding: 0.3rem 0.58rem;
		font-size: 0.75rem;
	}

	.output-ext-tag {
		font-size: 0.73rem;
		font-weight: 700;
		color: var(--cyber-cyan);
	}

	.merge-options {
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem 1.1rem;
	}

	.opt-check {
		display: inline-flex;
		align-items: center;
		gap: 0.45rem;
		font-size: 0.77rem;
		font-weight: 500;
		color: var(--text-secondary);
		cursor: pointer;
		user-select: none;
	}

	.opt-check code {
		font-family: var(--font-mono);
		font-size: 0.72rem;
		color: var(--cyber-sky);
	}

	.cyber-checkbox {
		width: 15px;
		height: 15px;
		accent-color: var(--cyber-cyan);
		cursor: pointer;
		flex-shrink: 0;
	}

	.merge-cta {
		padding: 0.62rem 1.15rem;
		font-size: 0.82rem;
	}

	.error-banner {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.6rem 0.8rem;
		border-radius: var(--radius-sm);
		background: var(--btn-danger-bg);
		border: 1px solid var(--btn-danger-border);
		color: var(--status-danger);
		font-size: 0.78rem;
	}

	.vault-filter-tabs {
		display: inline-flex;
		padding: 2px;
		border-radius: 6px;
		border: 1px solid var(--border-dim);
		background: var(--bg-input);
		gap: 2px;
	}

	.vtab {
		padding: 0.24rem 0.58rem;
		border-radius: 4px;
		border: none;
		background: transparent;
		color: var(--text-secondary);
		font-family: var(--font-sans);
		font-size: 0.71rem;
		font-weight: 600;
		cursor: pointer;
	}

	.vtab.active {
		background: linear-gradient(135deg, #0284c7, #2563eb);
		color: #ffffff;
	}

	.vault-rename-form {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.3rem;
	}

	.vault-rename-input {
		width: min(210px, 48vw);
		padding: 0.24rem 0.5rem;
		font-size: 0.72rem;
	}

	.vault-rename-err {
		width: 100%;
		font-size: 0.68rem;
		color: var(--status-danger);
	}

	.vault-body {
		padding: 0.95rem;
		display: flex;
		flex-direction: column;
		gap: 0.75rem;
	}

	.vault-controls {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.55rem;
	}

	.search-wrap {
		position: relative;
		flex: 1 1 240px;
		display: flex;
		align-items: center;
	}

	.search-icon {
		position: absolute;
		left: 0.65rem;
		color: var(--text-muted);
		pointer-events: none;
		display: inline-flex;
	}

	.search-input {
		padding-left: 2rem;
		font-size: 0.76rem;
	}

	.vault-bulk {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.45rem;
	}

	.select-all {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.7rem;
		font-weight: 700;
		color: var(--text-secondary);
		cursor: pointer;
	}

	.vault-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		max-height: 390px;
		overflow-y: auto;
	}

	.vault-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.5rem 0.75rem;
		padding: 0.55rem 0.75rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
		transition: border-color 140ms ease, background-color 140ms ease;
	}

	.vault-row:hover,
	.vault-row-active,
	.vault-row-checked {
		border-color: var(--cyber-cyan);
	}

	.vault-row-checked {
		background: var(--bg-hover);
	}

	.vault-main {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		min-width: 0;
		flex: 1 1 280px;
		cursor: pointer;
	}

	.ext-pill {
		flex-shrink: 0;
		padding: 0.2rem 0.45rem;
		border-radius: 6px;
		font-size: 0.66rem;
		font-weight: 700;
		border: 1px solid var(--border-dim);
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

	.cat-pill {
		flex-shrink: 0;
		padding: 0.16rem 0.42rem;
		border-radius: 5px;
		font-size: 0.62rem;
		font-weight: 700;
	}

	.cat-pill.cat-merged {
		background: var(--badge-cyan-bg);
		border: 1px solid var(--badge-cyan-border);
		color: var(--badge-cyan-text);
	}

	.cat-pill.cat-new {
		background: var(--csv-bg);
		border: 1px solid var(--csv-border);
		color: var(--csv-accent);
	}

	.cat-pill.cat-sesi {
		background: var(--badge-bg);
		border: 1px solid var(--badge-border);
		color: var(--text-primary);
	}

	.session-pick-pills,
	.session-filter-row {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.35rem;
	}

	.sesi-filter-label {
		font-size: 0.67rem;
		font-weight: 700;
		color: var(--text-muted);
		margin-right: 0.15rem;
	}

	.sesi-chip {
		padding: 0.22rem 0.56rem;
		border-radius: 6px;
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
		color: var(--text-secondary);
		font-size: 0.69rem;
		font-weight: 600;
		cursor: pointer;
	}

	.sesi-chip:hover {
		border-color: var(--cyber-sky);
		color: var(--text-heading);
	}

	.sesi-chip.active {
		color: #ffffff;
		border-color: transparent;
		background: linear-gradient(135deg, #0284c7, #2563eb);
	}

	.vault-info {
		min-width: 0;
		flex: 1;
	}

	.vault-name {
		font-size: 0.78rem;
		font-weight: 600;
		color: var(--text-primary);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.vault-meta {
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem;
		font-size: 0.66rem;
		color: var(--text-muted);
	}

	.vault-actions {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.35rem;
	}

	.empty-vault {
		padding: 1.1rem;
		text-align: center;
		border-radius: var(--radius-sm);
		border: 1px dashed var(--border-dim);
		background: var(--bg-subpanel);
		color: var(--text-muted);
		font-size: 0.75rem;
	}

	.link-audit-summary-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.55rem 0.85rem;
		padding: 0.65rem 0.85rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid rgba(56, 189, 248, 0.35);
	}

	.las-left {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.35rem 0.45rem;
		font-size: 0.72rem;
		color: var(--text-secondary);
	}

	.las-title {
		font-weight: 700;
		color: var(--cyber-cyan);
	}

	.las-warn {
		color: #f59e0b;
	}

	.las-actions {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.38rem;
	}

	@media (max-width: 720px) {
		.mode-grid {
			grid-template-columns: 1fr;
		}
		.locked-state {
			flex-direction: column;
		}
		.merge-cta {
			width: 100%;
		}
	}
</style>
