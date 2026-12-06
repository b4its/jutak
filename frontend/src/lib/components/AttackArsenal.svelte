<script lang="ts">
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import type { ToastLevel } from '#lib/components/CyberToastStack.svelte';
	import { formatBytes } from '#lib/utils/attackHelpers.ts';
	import {
		runAttack,
		type AttackMode,
		type AttackRunResult,
		type AttackTargetInfo
	} from '#lib/utils/attackApi.ts';

	interface Props {
		targets: AttackTargetInfo[];
		notify: (level: ToastLevel, title: string, message: string, durationMs?: number) => void;
	}

	let { targets, notify }: Props = $props();

	type Group = 'Layer 7' | 'Layer 3/4' | 'Recon';

	interface ModeMeta {
		value: AttackMode;
		label: string;
		group: Group;
		blurb: string;
		preset: { concurrency: number; durationSec: number; payload?: number };
		needsRaw?: boolean;
	}

	const MODES: ModeMeta[] = [
		{
			value: 'http_get_flood',
			label: 'HTTP GET Flood',
			group: 'Layer 7',
			blurb: 'Request GET masif dengan cache-buster agar CPU/RAM aplikasi bekerja.',
			preset: { concurrency: 24, durationSec: 10 }
		},
		{
			value: 'http_post_flood',
			label: 'HTTP POST Flood',
			group: 'Layer 7',
			blurb: 'POST form kecil berulang, memaksa jalur write/logika aplikasi.',
			preset: { concurrency: 16, durationSec: 10 }
		},
		{
			value: 'slowloris',
			label: 'Slowloris',
			group: 'Layer 7',
			blurb: 'Koneksi ditahan dengan header parsial, tidak pernah ditutup.',
			preset: { concurrency: 50, durationSec: 20 }
		},
		{
			value: 'tcp_connect_flood',
			label: 'TCP Connect Flood',
			group: 'Layer 3/4',
			blurb: 'Buka/tutup koneksi TCP secepat mungkin untuk memenuhi accept queue.',
			preset: { concurrency: 48, durationSec: 10 }
		},
		{
			value: 'tls_flood',
			label: 'TLS Handshake Flood',
			group: 'Layer 7',
			blurb: 'Handshake TLS berulang memaksa CPU target menghitung kripto.',
			preset: { concurrency: 24, durationSec: 10 }
		},
		{
			value: 'udp_flood',
			label: 'UDP Flood',
			group: 'Layer 3/4',
			blurb: 'Datagram ke port acak; memicu ICMP unreachable balik ke target.',
			preset: { concurrency: 4, durationSec: 10, payload: 1200 }
		},
		{
			value: 'icmp_flood',
			label: 'ICMP Flood',
			group: 'Layer 3/4',
			blurb: 'Echo request bertubi-tubi agar target sibuk membalas.',
			preset: { concurrency: 2, durationSec: 10, payload: 56 },
			needsRaw: true
		},
		{
			value: 'syn_flood',
			label: 'SYN Flood',
			group: 'Layer 3/4',
			blurb: 'SYN tanpa ACK dengan source IP acak (half-open).',
			preset: { concurrency: 4, durationSec: 10 },
			needsRaw: true
		},
		{
			value: 'dns_amplification',
			label: 'DNS Amplification',
			group: 'Layer 3/4',
			blurb: 'Query kecil ke resolver publik, sumber di-spoof ke target.',
			preset: { concurrency: 2, durationSec: 10 },
			needsRaw: true
		},
		{
			value: 'recon',
			label: 'Recon (SQLi / file)',
			group: 'Recon',
			blurb: 'Probe non-destruktif: error SQLi, traversal, file sensitif.',
			preset: { concurrency: 1, durationSec: 15 }
		},
		{
			value: 'shell_hunt',
			label: 'Shell Hunt (upload)',
			group: 'Recon',
			blurb: 'Deteksi form upload, unggah shell PHP kecil, verifikasi eksekusi.',
			preset: { concurrency: 1, durationSec: 15 }
		}
	];

	const SHOULD_SEND = new Set(['http_get_flood', 'http_post_flood', 'slowloris']);
	const USES_PORT = new Set([
		'udp_flood',
		'syn_flood',
		'slowloris',
		'tcp_connect_flood',
		'tls_flood'
	]);

	interface TargetRunEntry {
		mode: AttackMode;
		modeLabel: string;
		url: string;
		result?: AttackRunResult;
		error?: string;
	}

	let runAllModes = $state(false);
	let mode = $state<AttackMode>('http_get_flood');
	let durationSec = $state(10);
	let concurrency = $state(24);
	let rateLimit = $state(0);
	let timeoutMs = $state(5000);
	let port = $state<number | ''>('');
	let payloadBytes = $state(1200);
	let randomPorts = $state(true);
	let resolvers = $state('1.1.1.1, 8.8.8.8');
	let qtype = $state(255);
	let pathOverride = $state('');

	let running = $state(false);
	let error = $state<string | null>(null);
	let progress = $state<{
		completed: number;
		total: number;
		currentMode: string;
		currentUrl: string;
	} | null>(null);
	let results = $state<TargetRunEntry[]>([]);
	let controller: AbortController | null = null;

	const meta = $derived(MODES.find((item) => item.value === mode) ?? MODES[0]);
	const activeModes = $derived(runAllModes ? MODES : [meta]);
	const needsRaw = $derived(runAllModes || Boolean(meta.needsRaw));
	const usesPort = $derived(runAllModes || USES_PORT.has(mode));
	const showPayload = $derived(runAllModes || mode === 'udp_flood' || mode === 'icmp_flood');
	const showPathOverride = $derived(runAllModes || SHOULD_SEND.has(mode));
	const showRandomPorts = $derived(runAllModes || mode === 'udp_flood');
	const showDnsFields = $derived(runAllModes || mode === 'dns_amplification');
	const queueTargets = $derived.by(() => {
		const seen = new Set<string>();
		const list: AttackTargetInfo[] = [];
		for (const item of targets) {
			const trimmed = item.url.trim();
			if (!trimmed || seen.has(trimmed)) continue;
			seen.add(trimmed);
			list.push(item);
		}
		return list;
	});

	const summary = $derived.by(() => {
		let sent = 0;
		let bytesSent = 0;
		let bytesReceived = 0;
		let errors = 0;
		let okCount = 0;
		let failCount = 0;
		let rateSum = 0;
		let rateCount = 0;
		const statusCounts: Record<string, number> = {};
		const findings: Array<AttackRunResult['findings'][number] & { targetUrl: string }> = [];

		for (const entry of results) {
			if (!entry.result) {
				failCount += 1;
				errors += 1;
				continue;
			}
			const r = entry.result;
			sent += r.sent;
			bytesSent += r.bytes_sent;
			bytesReceived += r.bytes_received;
			errors += r.errors;
			rateSum += r.rate_per_sec;
			rateCount += 1;
			if (r.ok) okCount += 1;
			else failCount += 1;
			for (const [status, count] of Object.entries(r.status_counts)) {
				statusCounts[status] = (statusCounts[status] ?? 0) + count;
			}
			for (const f of r.findings) {
				findings.push({ ...f, targetUrl: entry.url });
			}
		}

		return {
			sent,
			bytesSent,
			bytesReceived,
			errors,
			okCount,
			failCount,
			avgRate: rateCount > 0 ? Math.round(rateSum / rateCount) : 0,
			statusCounts,
			findings
		};
	});

	function applyMode(next: AttackMode) {
		runAllModes = false;
		mode = next;
		const preset = MODES.find((item) => item.value === next)?.preset;
		if (preset) {
			durationSec = preset.durationSec;
			concurrency = preset.concurrency;
			if (preset.payload) payloadBytes = preset.payload;
		}
		error = null;
		results = [];
		progress = null;
	}

	function selectAllModes() {
		runAllModes = true;
		error = null;
		results = [];
		progress = null;
	}

	function guessPort(raw: string): number {
		try {
			const parsed = new URL(raw.startsWith('http') ? raw : `https://${raw}`);
			return parsed.port ? Number(parsed.port) : parsed.protocol === 'https:' ? 443 : 80;
		} catch {
			return 443;
		}
	}

	function buildOptions(targetMode: AttackMode): Record<string, unknown> {
		const options: Record<string, unknown> = {};
		if (SHOULD_SEND.has(targetMode) && pathOverride.trim()) options.path = pathOverride.trim();
		if (USES_PORT.has(targetMode) && port) options.port = Number(port);
		if ((targetMode === 'udp_flood' || targetMode === 'icmp_flood') && payloadBytes) {
			options.payload_bytes = payloadBytes;
		}
		if (targetMode === 'udp_flood') options.random_ports = randomPorts;
		if (targetMode === 'dns_amplification') {
			options.resolvers = resolvers
				.split(/[\s,]+/)
				.map((item) => item.trim())
				.filter(Boolean);
			options.qtype = qtype;
		}
		return options;
	}

	async function execute() {
		if (queueTargets.length === 0) {
			error = 'Attack Queue kosong. Klik SCAN TARGETS terlebih dahulu.';
			return;
		}

		const modesToRun = activeModes;
		const totalRuns = modesToRun.length * queueTargets.length;
		const modeSummaryLabel = runAllModes ? `Semua Mode (${modesToRun.length})` : meta.label;

		running = true;
		error = null;
		results = [];
		progress = {
			completed: 0,
			total: totalRuns,
			currentMode: modesToRun[0].label,
			currentUrl: queueTargets[0].url
		};
		controller = new AbortController();
		const signal = controller.signal;

		let completed = 0;

		try {
			// Target-major: all vectors hammer one link simultaneously, then the
			// queue moves on to the next link. This guarantees every attack type
			// is applied to the same link instead of finishing a mode across all
			// links first.
			for (const target of queueTargets) {
				if (signal.aborted) break;

				progress = {
					completed,
					total: totalRuns,
					currentMode: `Semua Mode (${modesToRun.length})`,
					currentUrl: target.url
				};

				await Promise.all(
					modesToRun.map(async (currentMode) => {
						if (signal.aborted) return;
						const options = buildOptions(currentMode.value);

						try {
							const response = await runAttack(
								{
									url: target.url,
									mode: currentMode.value,
									duration_ms: Math.round(durationSec * 1000),
									concurrency,
									rate_limit: rateLimit > 0 ? rateLimit : undefined,
									timeout_ms: timeoutMs,
									options
								},
								signal
							);
							results = [
								...results,
								{
									mode: currentMode.value,
									modeLabel: currentMode.label,
									url: target.url,
									result: response
								}
							];
						} catch (err) {
							if (signal.aborted) return;
							const message = err instanceof Error ? err.message : 'Run gagal.';
							results = [
								...results,
								{
									mode: currentMode.value,
									modeLabel: currentMode.label,
									url: target.url,
									error: message
								}
							];
						}

						completed += 1;
						progress = {
							completed,
							total: totalRuns,
							currentMode: currentMode.label,
							currentUrl: target.url
						};
					})
				);
			}

			if (signal.aborted) {
				notify(
					'info',
					'DIHENTIKAN',
					`${modeSummaryLabel} dihentikan (${results.length}/${totalRuns} eksekusi).`
				);
			} else if (summary.okCount > 0) {
				notify(
					'success',
					'ARSENAL SELESAI',
					`${modeSummaryLabel}: ${summary.okCount}/${totalRuns} sukses · ${summary.sent.toLocaleString('id-ID')} paket`
				);
			} else {
				const firstReason = results.map(failureReason).find((r): r is string => Boolean(r));
				error = firstReason
					? `Semua ${totalRuns} eksekusi gagal: ${firstReason}`
					: `Semua ${totalRuns} eksekusi gagal dijalankan.`;
				notify('warning', 'ARSENAL GAGAL', error);
			}
		} finally {
			running = false;
			controller = null;
		}
	}

	function failureReason(entry: TargetRunEntry): string | null {
		if (entry.error) return entry.error;
		const r = entry.result;
		if (!r) return 'Eksekusi gagal tanpa detail dari server.';
		if (r.error && r.error.trim()) return r.error.trim();
		if (!r.ok) {
			if (r.notes.length > 0) return r.notes.join(' · ');
			const statuses = Object.entries(r.status_counts)
				.map(([k, v]) => `${k}×${v}`)
				.join(', ');
			if (statuses) return `Target merespons gagal (${statuses}, ${r.errors} error).`;
			return `Eksekusi gagal (${r.errors} error, ${r.sent} paket terkirim).`;
		}
		return null;
	}

	function stop() {
		controller?.abort();
	}

	function snakeBadge(label: string): string {
		return label.toUpperCase().replace(/[^A-Z0-9]+/g, '_');
	}
</script>

<div class="cyber-panel arsenal-panel" id="arsenal">
	<div class="cyber-panel-header">
		<div class="terminal-label">
			<CyberIcon name="send" size={15} />
			<span>Attack Arsenal</span>
		</div>
		<span class="micro-pill mono">{runAllModes ? `ALL_${MODES.length}_MODES` : snakeBadge(meta.label)}</span>
	</div>

	<div class="panel-body">
		<div class="mode-grid">
			<button
				type="button"
				class="mode-chip mode-chip-all"
				class:active={runAllModes}
				disabled={running}
				onclick={selectAllModes}
				title="Jalankan semua jenis serangan secara berurutan ke seluruh Attack Queue"
			>
				<span class="mode-group mono">ALL · {MODES.length} MODE</span>
				<span class="mode-label">Semua Jenis Serangan</span>
			</button>
			{#each MODES as item (item.value)}
				<button
					type="button"
					class="mode-chip"
					class:active={runAllModes || mode === item.value}
					disabled={running}
					onclick={() => applyMode(item.value)}
					title={item.blurb}
				>
					<span class="mode-group mono">{item.group}</span>
					<span class="mode-label">{item.label}</span>
				</button>
			{/each}
		</div>

		<p class="mode-blurb mono">
			{#if runAllModes}
				Eksekusi semua {MODES.length} jenis serangan satu per satu ke seluruh target di Attack Queue.
			{:else}
				{meta.blurb}
			{/if}
		</p>

		<div class="field">
			<span class="field-label mono">TARGET URL (ATTACK QUEUE · {queueTargets.length})</span>
			{#if queueTargets.length === 0}
				<div class="queue-targets-empty mono">
					Belum ada target di Attack Queue. Klik SCAN TARGETS terlebih dahulu.
				</div>
			{:else}
				<div class="queue-targets-box mono" aria-label="Target URL dari Attack Queue">
					{#each queueTargets as target, index (target.id)}
						<div
							class="queue-target-row"
							class:active={running && progress?.currentUrl === target.url}
						>
							<span class="queue-target-idx">{index + 1}.</span>
							<span class="queue-target-url">{target.url}</span>
						</div>
					{/each}
				</div>
			{/if}
		</div>

		<div class="param-grid">
			<label class="field">
				<span class="field-label mono">DURASI (DETIK)</span>
				<input
					class="cyber-input mono"
					type="number"
					min="1"
					max="60"
					bind:value={durationSec}
					disabled={running || (!runAllModes && mode === 'recon')}
				/>
			</label>
			<label class="field">
				<span class="field-label mono">CONCURRENCY</span>
				<input
					class="cyber-input mono"
					type="number"
					min="1"
					max="128"
					bind:value={concurrency}
					disabled={running || (!runAllModes && mode === 'recon')}
				/>
			</label>
			<label class="field">
				<span class="field-label mono">RATE LIMIT /S (0 = tanpa)</span>
				<input
					class="cyber-input mono"
					type="number"
					min="0"
					max="200000"
					bind:value={rateLimit}
					disabled={running || (!runAllModes && mode === 'recon')}
				/>
			</label>
			<label class="field">
				<span class="field-label mono">TIMEOUT (MS)</span>
				<input
					class="cyber-input mono"
					type="number"
					min="500"
					max="30000"
					step="500"
					bind:value={timeoutMs}
					disabled={running}
				/>
			</label>
			{#if usesPort}
				<label class="field">
					<span class="field-label mono">PORT (OPSIONAL)</span>
					<input
						class="cyber-input mono"
						type="number"
						min="1"
						max="65535"
						bind:value={port}
						placeholder={String(guessPort(queueTargets[0]?.url ?? ''))}
						disabled={running}
					/>
				</label>
			{/if}
			{#if showPathOverride}
				<label class="field span-2">
					<span class="field-label mono">PATH OVERRIDE (OPSIONAL)</span>
					<input
						class="cyber-input mono"
						bind:value={pathOverride}
						placeholder="/"
						disabled={running}
					/>
				</label>
			{/if}
			{#if showPayload}
				<label class="field">
					<span class="field-label mono">PAYLOAD (BYTE)</span>
					<input
						class="cyber-input mono"
						type="number"
						min="8"
						max="60000"
						bind:value={payloadBytes}
						disabled={running}
					/>
				</label>
			{/if}
			{#if showRandomPorts}
				<label class="toggle-row compact">
					<input type="checkbox" bind:checked={randomPorts} disabled={running} />
					<span>Port acak</span>
				</label>
			{/if}
			{#if showDnsFields}
				<label class="field span-2">
					<span class="field-label mono">RESOLVER (PISAH KOMA)</span>
					<input class="cyber-input mono" bind:value={resolvers} disabled={running} />
				</label>
				<label class="field">
					<span class="field-label mono">QTYPE</span>
					<input
						class="cyber-input mono"
						type="number"
						min="1"
						max="65535"
						bind:value={qtype}
						disabled={running}
					/>
				</label>
			{/if}
		</div>

		{#if needsRaw}
			<div class="linear-note mono">
				<CyberIcon name="alert" size={12} />
				<span>Mode ini memakai raw socket. Backend menolaknya kecuali JUTAK_ALLOW_RAW_SOCKET=1, target ada di JUTAK_RAW_SOCKET_ALLOWLIST, dan container punya CAP_NET_RAW.</span>
			</div>
		{/if}

		<div class="control-actions">
			{#if running}
				<button type="button" class="cyber-btn cyber-btn-danger" onclick={stop}>
					<CyberIcon name="x" size={14} />
					<span>STOP</span>
				</button>
			{:else}
				<button
					type="button"
					class="cyber-btn cyber-btn-primary"
					onclick={execute}
					disabled={queueTargets.length === 0}
				>
					<CyberIcon name="play" size={14} />
					<span>EXECUTE ({activeModes.length} mode × {queueTargets.length} target)</span>
				</button>
			{/if}
			{#if running && progress}
				<span class="hint mono">
					[{progress.completed}/{progress.total}] {progress.currentMode} → {progress.currentUrl}
				</span>
			{:else}
				<span class="hint mono">
					{runAllModes
						? `menyerang semua ${queueTargets.length} target dengan ${MODES.length} mode berurutan`
						: 'menyerang semua target di Attack Queue secara berurutan'}
				</span>
			{/if}
		</div>

		{#if error}
			<div class="inline-alert error">
				<CyberIcon name="alert" size={14} />
				<span>{error}</span>
			</div>
		{/if}

		{#if results.length > 0}
			<div class="result-block">
				<div class="result-head mono">
					<span>
						{runAllModes ? `Semua Mode (${MODES.length})` : meta.label} · {results.length}/{activeModes.length *
							queueTargets.length} eksekusi
					</span>
					<strong class:bad={summary.okCount === 0}>
						{summary.okCount} OK · {summary.failCount} GAGAL
					</strong>
				</div>

				<div class="metrics">
					<div><span class="mono">TERKIRIM</span><strong>{summary.sent.toLocaleString('id-ID')}</strong></div>
					<div><span class="mono">AVG RATE/S</span><strong>{summary.avgRate}</strong></div>
					<div><span class="mono">BYTE OUT</span><strong>{formatBytes(summary.bytesSent)}</strong></div>
					<div><span class="mono">BYTE IN</span><strong>{formatBytes(summary.bytesReceived)}</strong></div>
					<div><span class="mono">ERROR</span><strong>{summary.errors.toLocaleString('id-ID')}</strong></div>
				</div>

				{#if Object.keys(summary.statusCounts).length > 0}
					<div class="status-row mono">
						{#each Object.entries(summary.statusCounts) as [status, count] (status)}
							<span class="status-tag">{status} × {count}</span>
						{/each}
					</div>
				{/if}

				<ul class="target-results">
					{#each results as entry (`${entry.mode}:${entry.url}`)}
						{@const reason = failureReason(entry)}
						<li class="target-result-item" class:bad={!entry.result?.ok}>
							<div class="target-result-head mono">
								<span class="target-result-url">
									<span class="target-result-mode">[{entry.modeLabel}]</span>
									{entry.url}
									{#if entry.result}
										({entry.result.target_ip ?? '?'}:{entry.result.target_port})
									{/if}
								</span>
								{#if entry.result}
									<span class="target-result-stat">
										{entry.result.sent.toLocaleString('id-ID')} pkt · {entry.result.rate_per_sec}/s ·
										<strong class:bad={!entry.result.ok}>{entry.result.ok ? 'OK' : 'GAGAL'}</strong>
									</span>
								{:else}
									<strong class="bad">ERROR</strong>
								{/if}
							</div>
							{#if reason}
								<p class="result-note result-error mono">Alasan: {reason}</p>
							{/if}
							{#if entry.result?.notes.length && (!reason || entry.result.notes.join(' · ') !== reason)}
								{#each entry.result.notes as note}
									<p class="result-note mono">{note}</p>
								{/each}
							{/if}
						</li>
					{/each}
				</ul>

				{#if summary.findings.length > 0}
					<ul class="findings">
						{#each summary.findings as finding}
							<li class="sev-{finding.severity}">
								<span class="finding-kind mono">{finding.kind}{finding.status ? ` · ${finding.status}` : ''}</span>
								<span>{finding.detail}</span>
								{#if finding.url || finding.targetUrl}
									<a
										class="finding-url mono"
										href={finding.url ?? finding.targetUrl}
										target="_blank"
										rel="noreferrer noopener"
									>
										{finding.url ?? finding.targetUrl}
									</a>
								{/if}
							</li>
						{/each}
					</ul>
				{/if}
			</div>
		{/if}
	</div>
</div>

<style>
	.mode-grid {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
		gap: 0.5rem;
		margin-bottom: 0.6rem;
	}

	.mode-chip {
		display: flex;
		flex-direction: column;
		gap: 0.2rem;
		padding: 0.5rem 0.6rem;
		text-align: left;
		background: var(--bg-subpanel, #0b1220);
		border: 1px solid var(--border-dim, #1e3a5f);
		color: var(--text-main, #cfe7ff);
		cursor: pointer;
		transition: border-color 120ms ease, background 120ms ease;
	}

	.mode-chip:hover:not(:disabled) {
		border-color: var(--accent-cyan, #22d3ee);
	}

	.mode-chip.active {
		border-color: var(--accent-cyan, #22d3ee);
		background: rgba(34, 211, 238, 0.12);
		box-shadow: inset 0 0 12px rgba(34, 211, 238, 0.18);
	}

	.mode-chip:disabled {
		opacity: 0.55;
		cursor: not-allowed;
	}

	.mode-group {
		font-size: 0.62rem;
		letter-spacing: 0.12em;
		opacity: 0.65;
	}

	.mode-label {
		font-size: 0.82rem;
		font-weight: 600;
	}

	.mode-blurb {
		margin: 0 0 0.8rem;
		font-size: 0.72rem;
		color: var(--text-dim, #7d9bbd);
	}

	.queue-targets-empty {
		padding: 0.55rem 0.7rem;
		border: 1px dashed var(--border-dim, #1e3a5f);
		background: rgba(6, 12, 22, 0.55);
		font-size: 0.74rem;
		color: var(--text-dim, #7d9bbd);
	}

	.queue-targets-box {
		max-height: 120px;
		overflow-y: auto;
		border: 1px solid var(--border-dim, #1e3a5f);
		background: var(--bg-subpanel, #0b1220);
		padding: 0.35rem 0.55rem;
		display: flex;
		flex-direction: column;
		gap: 0.2rem;
	}

	.queue-target-row {
		display: flex;
		gap: 0.45rem;
		font-size: 0.73rem;
		line-height: 1.35;
		color: var(--text-main, #cfe7ff);
		word-break: break-all;
	}

	.queue-target-row.active {
		color: var(--accent-cyan, #22d3ee);
	}

	.queue-target-idx {
		opacity: 0.55;
		flex-shrink: 0;
	}

	.target-results {
		list-style: none;
		padding: 0;
		margin: 0.65rem 0 0;
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
		max-height: 220px;
		overflow-y: auto;
	}

	.target-result-item {
		border: 1px solid var(--border-dim, #1e3a5f);
		padding: 0.35rem 0.5rem;
		background: rgba(11, 18, 32, 0.6);
	}

	.target-result-head {
		display: flex;
		justify-content: space-between;
		gap: 0.6rem;
		font-size: 0.7rem;
		word-break: break-all;
	}

	.target-result-mode {
		color: var(--accent-cyan, #22d3ee);
		margin-right: 0.35rem;
	}

	.target-result-stat {
		flex-shrink: 0;
	}

	.target-result-stat strong {
		color: var(--accent-cyan, #22d3ee);
	}

	.target-result-stat strong.bad,
	.target-result-head strong.bad {
		color: #f87171;
	}

	.param-grid {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 0.5rem;
	}

	.span-2 {
		grid-column: span 2;
	}

	.toggle-row.compact {
		align-self: end;
		margin-bottom: 0.35rem;
	}

	.hint {
		font-size: 0.68rem;
		color: var(--text-dim, #7d9bbd);
		align-self: center;
	}

	.result-block {
		margin-top: 0.8rem;
		border: 1px solid var(--border-dim, #1e3a5f);
		background: rgba(6, 12, 22, 0.75);
		padding: 0.7rem;
	}

	.result-head {
		display: flex;
		justify-content: space-between;
		gap: 0.6rem;
		font-size: 0.72rem;
		margin-bottom: 0.6rem;
		word-break: break-all;
	}

	.result-head strong {
		color: var(--accent-cyan, #22d3ee);
	}

	.result-head strong.bad {
		color: #f87171;
	}

	.metrics {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(90px, 1fr));
		gap: 0.4rem;
	}

	.metrics div {
		display: flex;
		flex-direction: column;
		gap: 0.15rem;
		padding: 0.35rem 0.45rem;
		border: 1px solid var(--border-dim, #1e3a5f);
	}

	.metrics span {
		font-size: 0.6rem;
		opacity: 0.7;
	}

	.metrics strong {
		font-size: 0.92rem;
	}

	.status-row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		margin-top: 0.5rem;
	}

	.status-tag {
		padding: 0.1rem 0.35rem;
		border: 1px solid var(--border-dim, #1e3a5f);
		font-size: 0.68rem;
	}

	.result-note {
		margin: 0.45rem 0 0;
		font-size: 0.7rem;
		color: var(--text-dim, #7d9bbd);
		word-break: break-word;
	}

	.result-error {
		color: #f87171;
	}

	.findings {
		list-style: none;
		padding: 0;
		margin: 0.6rem 0 0;
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
	}

	.findings li {
		border-left: 3px solid var(--border-dim, #1e3a5f);
		padding: 0.25rem 0.5rem;
		font-size: 0.74rem;
		display: flex;
		flex-direction: column;
		gap: 0.15rem;
	}

	.findings li.sev-warn {
		border-left-color: #fbbf24;
	}

	.finding-kind {
		font-size: 0.66rem;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: #fbbf24;
	}

	.finding-url {
		font-size: 0.66rem;
		word-break: break-all;
		opacity: 0.8;
	}

	@media (max-width: 900px) {
		.param-grid {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
</style>
