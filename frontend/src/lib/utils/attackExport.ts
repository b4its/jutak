export interface AttackExportHybrid {
	sent: number;
	bytes_sent: number;
	bytes_received: number;
	errors: number;
	stages: number;
	cycles: number;
	findings: number;
	shells: string[];
	stageFailures?: { stage: string; reason: string }[];
}

export interface AttackExportProbe {
	status: number | null;
	final_url: string | null;
	latency_ms: number;
	queue_wait_ms: number;
	content_type: string | null;
	server: string | null;
	error_kind: string | null;
	error: string | null;
}

export interface AttackExportItem {
	url: string;
	raw?: string;
	canonical: string;
	registered_domain: string;
	source_path: string;
	source_name: string;
	source_row: number | null;
	source_kind: string;
	status: string;
	verdict?: string;
	round?: number;
	progress: number;
	startedAt?: number;
	finishedAt?: string;
	stage?: string;
	error?: string;
	result?: AttackExportProbe;
	hybrid?: AttackExportHybrid;
}

export interface AttackExportSummary {
	total: number;
	queued: number;
	running: number;
	alive: number;
	blocked: number;
	failed: number;
	down: number;
	finished: number;
	overall_progress: number;
	alive_rate: number;
	shells: number;
}

export interface AttackExportMeta {
	client_ip: string;
	exported_at: string;
	phase: 'running' | 'paused' | 'idle';
	summary: AttackExportSummary;
}

export type AttackExportFormat = 'csv' | 'json';

function buildHybridExport(hybrid?: AttackExportHybrid) {
	if (!hybrid) return undefined;
	return {
		stages: hybrid.stages,
		cycles: hybrid.cycles,
		sent: hybrid.sent,
		bytes_sent: hybrid.bytes_sent,
		bytes_received: hybrid.bytes_received,
		errors: hybrid.errors,
		findings: hybrid.findings,
		shells: [...hybrid.shells],
		stage_failures: (hybrid.stageFailures ?? []).map((failure) => ({
			stage: failure.stage,
			reason: failure.reason
		}))
	};
}

function buildTargetExport(item: AttackExportItem) {
	return {
		url: item.url,
		raw: item.raw ?? item.url,
		canonical: item.canonical,
		registered_domain: item.registered_domain,
		source_name: item.source_name,
		source_path: item.source_path,
		source_row: item.source_row,
		source_kind: item.source_kind,
		status: item.status,
		verdict: item.verdict ?? null,
		round: item.round ?? null,
		progress: item.progress,
		stage: item.stage ?? null,
		started_at: item.startedAt ? new Date(item.startedAt).toISOString() : null,
		finished_at: item.finishedAt ?? null,
		error: item.error ?? null,
		probe: item.result
			? {
					status: item.result.status,
					final_url: item.result.final_url,
					latency_ms: item.result.latency_ms,
					queue_wait_ms: item.result.queue_wait_ms,
					content_type: item.result.content_type,
					server: item.result.server,
					error_kind: item.result.error_kind,
					error: item.result.error
				}
			: null,
		assault: buildHybridExport(item.hybrid) ?? null
	};
}

export function buildAttackExportJson(
	items: readonly AttackExportItem[],
	meta: AttackExportMeta
): string {
	return JSON.stringify(
		{
			exported_at: meta.exported_at,
			client_ip: meta.client_ip,
			phase: meta.phase,
			summary: meta.summary,
			targets: items.map(buildTargetExport)
		},
		null,
		2
	);
}

function csvCell(value: unknown): string {
	if (value === null || value === undefined) return '';
	const text = String(value);
	return /[",\r\n;]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text;
}

function csvRow(values: readonly unknown[]): string {
	return values.map(csvCell).join(',');
}

export function buildAttackExportCsv(items: readonly AttackExportItem[]): string {
	const header = [
		'url',
		'raw',
		'canonical',
		'registered_domain',
		'source_name',
		'source_path',
		'source_row',
		'source_kind',
		'status',
		'verdict',
		'round',
		'progress',
		'stage',
		'started_at',
		'finished_at',
		'error',
		'http_status',
		'final_url',
		'latency_ms',
		'queue_wait_ms',
		'content_type',
		'server',
		'error_kind',
		'probe_error',
		'assault_stages',
		'assault_cycles',
		'assault_sent',
		'assault_bytes_sent',
		'assault_bytes_received',
		'assault_errors',
		'assault_findings',
		'shells',
		'stage_failures'
	];

	const rows = items.map((item) =>
		csvRow([
			item.url,
			item.raw ?? item.url,
			item.canonical,
			item.registered_domain,
			item.source_name,
			item.source_path,
			item.source_row,
			item.source_kind,
			item.status,
			item.verdict ?? '',
			item.round ?? '',
			item.progress,
			item.stage ?? '',
			item.startedAt ? new Date(item.startedAt).toISOString() : '',
			item.finishedAt ?? '',
			item.error ?? '',
			item.result?.status ?? '',
			item.result?.final_url ?? '',
			item.result?.latency_ms ?? '',
			item.result?.queue_wait_ms ?? '',
			item.result?.content_type ?? '',
			item.result?.server ?? '',
			item.result?.error_kind ?? '',
			item.result?.error ?? '',
			item.hybrid?.stages ?? '',
			item.hybrid?.cycles ?? '',
			item.hybrid?.sent ?? '',
			item.hybrid?.bytes_sent ?? '',
			item.hybrid?.bytes_received ?? '',
			item.hybrid?.errors ?? '',
			item.hybrid?.findings ?? '',
			(item.hybrid?.shells ?? []).join('; '),
			(item.hybrid?.stageFailures ?? [])
				.map((failure) => `${failure.stage}: ${failure.reason}`)
				.join('; ')
		])
	);

	// Prefix the BOM so Excel opens non-ASCII URLs and error messages as UTF-8.
	return `\uFEFF${[csvRow(header), ...rows].join('\r\n')}`;
}

export function buildAttackExportFilename(
	format: AttackExportFormat,
	clientIp: string,
	exportedAt: string
): string {
	const safeIp = (clientIp || 'local').replace(/[^a-zA-Z0-9._-]/g, '_');
	const stamp = exportedAt.replace(/[:.]/g, '-');
	return `jutak-attack-results-${safeIp}-${stamp}.${format}`;
}

export function downloadAttackExport(filename: string, content: string, format: AttackExportFormat) {
	const mime =
		format === 'json' ? 'application/json;charset=utf-8' : 'text/csv;charset=utf-8';
	const blob = new Blob([content], { type: mime });
	const url = URL.createObjectURL(blob);
	const anchor = document.createElement('a');
	anchor.href = url;
	anchor.download = filename;
	anchor.click();
	setTimeout(() => URL.revokeObjectURL(url), 1000);
}
