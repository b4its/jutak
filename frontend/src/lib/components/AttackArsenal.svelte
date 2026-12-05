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
		}
	];

	const SHOULD_SEND = new Set(['http_get_flood', 'http_post_flood', 'slowloris']);
	const USES_PORT = new Set(['udp_flood', 'syn_flood', 'slowloris']);

	let url = $state('');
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
	let result = $state<AttackRunResult | null>(null);
	let controller: AbortController | null = null;

	const meta = $derived(MODES.find((item) => item.value === mode) ?? MODES[0]);
	const needsRaw = $derived(Boolean(meta.needsRaw));
	const usesPort = $derived(USES_PORT.has(mode));
	const showPayload = $derived(mode === 'udp_flood' || mode === 'icmp_flood');
	const uniqueTargets = $derived(targets.slice(0, 400));

	function applyMode(next: AttackMode) {
		mode = next;
		const preset = MODES.find((item) => item.value === next)?.preset;
		if (preset) {
			durationSec = preset.durationSec;
			concurrency = preset.concurrency;
			if (preset.payload) payloadBytes = preset.payload;
		}
		error = null;
		result = null;
	}

	function guessPort(raw: string): number {
		try {
			const parsed = new URL(raw.startsWith('http') ? raw : `https://${raw}`);
			return parsed.port ? Number(parsed.port) : parsed.protocol === 'https:' ? 443 : 80;
		} catch {
			return 443;
		}
	}

	async function execute() {
		const target = url.trim();
		if (!target) {
			error = 'Isi URL target terlebih dahulu.';
			return;
		}
		if (!/^https?:\/\//i.test(target) && !target.includes('.')) {
			error = 'URL tidak valid.';
			return;
		}

		running = true;
		error = null;
		result = null;
		controller = new AbortController();

		const options: Record<string, unknown> = {};
		if (pathOverride.trim()) options.path = pathOverride.trim();
		if (usesPort && port) options.port = Number(port);
		if (showPayload) options.payload_bytes = payloadBytes;
		if (mode === 'udp_flood') options.random_ports = randomPorts;
		if (mode === 'dns_amplification') {
			options.resolvers = resolvers
				.split(/[\s,]+/)
				.map((item) => item.trim())
				.filter(Boolean);
			options.qtype = qtype;
		}

		try {
			const response = await runAttack(
				{
					url: target,
					mode,
					duration_ms: Math.round(durationSec * 1000),
					concurrency,
					rate_limit: rateLimit > 0 ? rateLimit : undefined,
					timeout_ms: timeoutMs,
					options
				},
				controller.signal
			);
			result = response;
			if (response.ok) {
				notify(
					'success',
					'MODE SELESAI',
					`${meta.label}: ${response.sent.toLocaleString('id-ID')} paket · ${response.rate_per_sec}/s`
				);
			} else {
				error = response.notes.join(' ') || response.error || 'Run gagal.';
				notify('warning', 'MODE GAGAL', error);
			}
		} catch (err) {
			if (controller.signal.aborted) {
				notify('info', 'DIHENTIKAN', `${meta.label} dihentikan.`);
			} else {
				error = err instanceof Error ? err.message : 'Run gagal.';
				notify('error', 'MODE ERROR', error);
			}
		} finally {
			running = false;
			controller = null;
		}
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
		<span class="micro-pill mono">{snakeBadge(meta.label)}</span>
	</div>

	<div class="panel-body">
		<div class="mode-grid">
			{#each MODES as item (item.value)}
				<button
					type="button"
					class="mode-chip"
					class:active={mode === item.value}
					disabled={running}
					onclick={() => applyMode(item.value)}
					title={item.blurb}
				>
					<span class="mode-group mono">{item.group}</span>
					<span class="mode-label">{item.label}</span>
				</button>
			{/each}
		</div>

		<p class="mode-blurb mono">{meta.blurb}</p>

		<label class="field">
			<span class="field-label mono">TARGET URL</span>
			<input
				class="cyber-input mono"
				list="arsenal-targets"
				bind:value={url}
				placeholder="https://target.example/path"
				disabled={running}
				spellcheck="false"
			/>
			<datalist id="arsenal-targets">
				{#each uniqueTargets as target (target.id)}
					<option value={target.url}>{target.registered_domain}</option>
				{/each}
			</datalist>
		</label>

		<div class="param-grid">
			<label class="field">
				<span class="field-label mono">DURASI (DETIK)</span>
				<input
					class="cyber-input mono"
					type="number"
					min="1"
					max="60"
					bind:value={durationSec}
					disabled={running || mode === 'recon'}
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
					disabled={running || mode === 'recon'}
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
					disabled={running || mode === 'recon'}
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
						placeholder={String(guessPort(url))}
						disabled={running}
					/>
				</label>
			{/if}
			{#if SHOULD_SEND.has(mode)}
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
			{#if mode === 'udp_flood'}
				<label class="toggle-row compact">
					<input type="checkbox" bind:checked={randomPorts} disabled={running} />
					<span>Port acak</span>
				</label>
			{/if}
			{#if mode === 'dns_amplification'}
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
				<span>Mode ini butuh raw socket (CAP_NET_RAW). Bila container non-root, aktifkan cap_add: NET_RAW.</span>
			</div>
		{/if}

		<div class="control-actions">
			{#if running}
				<button type="button" class="cyber-btn cyber-btn-danger" onclick={stop}>
					<CyberIcon name="x" size={14} />
					<span>STOP</span>
				</button>
			{:else}
				<button type="button" class="cyber-btn cyber-btn-primary" onclick={execute}>
					<CyberIcon name="play" size={14} />
					<span>EXECUTE</span>
				</button>
			{/if}
			<span class="hint mono">hanya satu run aktif per tab</span>
		</div>

		{#if error}
			<div class="inline-alert error">
				<CyberIcon name="alert" size={14} />
				<span>{error}</span>
			</div>
		{/if}

		{#if result}
			<div class="result-block">
				<div class="result-head mono">
					<span>{result.mode} → {result.target_ip ?? '?'}:{result.target_port}</span>
					<strong class:bad={!result.ok}>{result.ok ? 'OK' : 'GAGAL'}</strong>
				</div>

				<div class="metrics">
					<div><span class="mono">TERKIRIM</span><strong>{result.sent.toLocaleString('id-ID')}</strong></div>
					<div><span class="mono">RATE/S</span><strong>{result.rate_per_sec}</strong></div>
					<div><span class="mono">BYTE OUT</span><strong>{formatBytes(result.bytes_sent)}</strong></div>
					<div><span class="mono">BYTE IN</span><strong>{formatBytes(result.bytes_received)}</strong></div>
					<div><span class="mono">ERROR</span><strong>{result.errors.toLocaleString('id-ID')}</strong></div>
				</div>

				{#if Object.keys(result.status_counts).length > 0}
					<div class="status-row mono">
						{#each Object.entries(result.status_counts) as [status, count] (status)}
							<span class="status-tag">{status} × {count}</span>
						{/each}
					</div>
				{/if}

				{#each result.notes as note}
					<p class="result-note mono">{note}</p>
				{/each}

				{#if result.findings.length > 0}
					<ul class="findings">
						{#each result.findings as finding}
							<li class="sev-{finding.severity}">
								<span class="finding-kind mono">{finding.kind}{finding.status ? ` · ${finding.status}` : ''}</span>
								<span>{finding.detail}</span>
								{#if finding.url}
									<a class="finding-url mono" href={finding.url} target="_blank" rel="noreferrer noopener">
										{finding.url}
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
