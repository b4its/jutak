export type AttackItemStatus =
	| 'queued'
	| 'waiting'
	| 'attacking'
	| 'success'
	| 'blocked'
	| 'failed'
	| 'down';

export type AttackVerdict = 'alive' | 'blocked' | 'dead' | 'network' | 'invalid';

export interface AttackTargetInfo {
	id: string;
	url: string;
	raw: string;
	canonical: string;
	registered_domain: string;
	source_path: string;
	source_name: string;
	source_row: number | null;
	source_kind: string;
	has_scheme: boolean;
}

export interface AttackSourceFileInfo {
	relative_path: string;
	filename: string;
	category: string;
	file_type: string;
	size: number;
	target_count: number;
}

export interface AttackTargetsResponse {
	ok: boolean;
	client_ip: string;
	targets: AttackTargetInfo[];
	source_files: AttackSourceFileInfo[];
	scanned_files: number;
	skipped_files: string[];
	total_candidates: number;
	unique_targets: number;
	invalid_candidates: number;
	truncated: boolean;
}

export interface AttackProbeResult {
	ok: boolean;
	url: string;
	final_url: string | null;
	status: number | null;
	status_text: string | null;
	latency_ms: number;
	queue_wait_ms: number;
	content_type: string | null;
	server: string | null;
	error_kind: string | null;
	error: string | null;
}

export type AttackMode =
	| 'http_get_flood'
	| 'http_post_flood'
	| 'slowloris'
	| 'tcp_connect_flood'
	| 'tls_flood'
	| 'udp_flood'
	| 'icmp_flood'
	| 'syn_flood'
	| 'dns_amplification'
	| 'recon'
	| 'shell_hunt';

export interface AttackRunOptions {
	path?: string;
	port?: number;
	payload_bytes?: number;
	random_ports?: boolean;
	resolvers?: string[];
	qtype?: number;
	connections?: number;
}

export interface AttackRunRequest {
	url: string;
	mode: AttackMode;
	duration_ms?: number;
	concurrency?: number;
	rate_limit?: number;
	timeout_ms?: number;
	options?: AttackRunOptions;
}

export interface ReconFinding {
	kind: string;
	severity: string;
	detail: string;
	url: string | null;
	status: number | null;
}

export interface AttackRunResult {
	ok: boolean;
	mode: string;
	url: string;
	target_ip: string | null;
	target_port: number;
	duration_ms: number;
	workers: number;
	sent: number;
	bytes_sent: number;
	bytes_received: number;
	errors: number;
	rate_per_sec: number;
	status_counts: Record<string, number>;
	findings: ReconFinding[];
	shells?: string[];
	notes: string[];
	error: string | null;
}

export interface AttackAssaultRequest {
	url: string;
	cycles?: number;
	stage_ms?: number;
	concurrency?: number;
	timeout_ms?: number;
	include_raw?: boolean;
	shell_hunt?: boolean;
	hold_ms?: number;
	budget_ms?: number;
}

export interface AttackStageFailure {
	stage: string;
	reason: string;
}

export interface AttackAssaultResult {
	ok: boolean;
	url: string;
	status: 'down' | 'alive' | 'blocked' | 'invalid' | 'failed' | string;
	target_ip: string | null;
	target_port: number;
	cycles_run: number;
	cycles_requested: number;
	vectors: number;
	duration_ms: number;
	sent: number;
	bytes_sent: number;
	bytes_received: number;
	errors: number;
	status_counts: Record<string, number>;
	findings: ReconFinding[];
	shells: string[];
	stage_failures: AttackStageFailure[];
	notes: string[];
	last_status: number | null;
	last_error: string | null;
	error: string | null;
}

export interface AttackTargetsRequest {
	session?: string;
	include_merged?: boolean;
	paths?: string[];
	limit?: number;
}

export interface StoredAttackResult {
	status: AttackItemStatus;
	verdict: AttackVerdict;
	finishedAt: string;
	result?: AttackProbeResult;
	error?: string;
}

async function readApiError(res: Response, fallback: string): Promise<string> {
	const raw = await res.text().catch(() => '');
	const trimmed = raw.trim();
	if (trimmed.startsWith('{')) {
		try {
			const parsed = JSON.parse(trimmed) as { error?: unknown; message?: unknown };
			if (typeof parsed.error === 'string' && parsed.error.trim()) return parsed.error.trim();
			if (typeof parsed.message === 'string' && parsed.message.trim()) return parsed.message.trim();
		} catch {
			// fall through to raw text
		}
	}
	if (trimmed) return trimmed.slice(0, 240);
	if (res.status === 502 || res.status === 503 || res.status === 504) {
		return 'Rust backend server is offline or unreachable';
	}
	return res.statusText || fallback;
}

export async function fetchAttackTargets(
	request: AttackTargetsRequest = {},
	signal?: AbortSignal
): Promise<AttackTargetsResponse> {
	const res = await fetch('/api/attack/targets', {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify(request),
		signal
	});
	if (!res.ok) {
		throw new Error(await readApiError(res, 'Failed loading isolated attack targets'));
	}
	return (await res.json()) as AttackTargetsResponse;
}

export async function probeAttackTarget(
	url: string,
	timeoutMs = 20000,
	signal?: AbortSignal
): Promise<AttackProbeResult> {
	const res = await fetch('/api/attack/probe', {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify({ url, timeout_ms: timeoutMs }),
		signal
	});
	if (!res.ok) {
		throw new Error(await readApiError(res, 'Attack probe failed'));
	}
	return (await res.json()) as AttackProbeResult;
}

export async function runAttack(
	request: AttackRunRequest,
	signal?: AbortSignal
): Promise<AttackRunResult> {
	const res = await fetch('/api/attack/run', {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify(request),
		signal
	});
	if (!res.ok) {
		throw new Error(await readApiError(res, 'Attack run failed'));
	}
	return (await res.json()) as AttackRunResult;
}

export async function runAssault(
	request: AttackAssaultRequest,
	signal?: AbortSignal
): Promise<AttackAssaultResult> {
	const res = await fetch('/api/attack/assault', {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify(request),
		signal
	});
	if (!res.ok) {
		throw new Error(await readApiError(res, 'Attack assault failed'));
	}
	return (await res.json()) as AttackAssaultResult;
}

export function verdictFromProbe(result: AttackProbeResult): AttackVerdict {
	if (!result.ok) {
		const kind = (result.error_kind ?? '').toLowerCase();
		if (kind === 'invalid_url' || kind === 'blocked_host' || kind === 'dns') {
			return 'invalid';
		}
		return 'network';
	}
	const status = result.status ?? 0;
	if (status >= 200 && status < 400) return 'alive';
	if (status === 401 || status === 403 || status === 429 || status === 451) return 'blocked';
	if (status >= 400) return 'dead';
	return 'alive';
}

export function statusFromProbe(result: AttackProbeResult): AttackItemStatus {
	const verdict = verdictFromProbe(result);
	if (verdict === 'alive') return 'success';
	if (verdict === 'blocked') return 'blocked';
	return 'failed';
}

export function attackStorageKey(clientIp: string): string {
	return `jutak-attack-results:v1:${clientIp}`;
}

export function loadStoredAttackResults(clientIp: string): Record<string, StoredAttackResult> {
	if (!clientIp || typeof localStorage === 'undefined') return {};
	try {
		const raw = localStorage.getItem(attackStorageKey(clientIp));
		if (!raw) return {};
		const parsed = JSON.parse(raw) as Record<string, StoredAttackResult>;
		return parsed && typeof parsed === 'object' ? parsed : {};
	} catch {
		return {};
	}
}

export function saveStoredAttackResults(
	clientIp: string,
	results: Record<string, StoredAttackResult>
): void {
	if (!clientIp || typeof localStorage === 'undefined') return;
	try {
		localStorage.setItem(attackStorageKey(clientIp), JSON.stringify(results));
	} catch {
		// Storage may be unavailable in private mode or full
	}
}

export function clearStoredAttackResults(clientIp: string): void {
	if (!clientIp || typeof localStorage === 'undefined') return;
	try {
		localStorage.removeItem(attackStorageKey(clientIp));
	} catch {
		// Ignore storage restrictions
	}
}
