import {
	canonicalizeCompetitionLink,
	detectDatasetLinkColumns,
	extractRegisteredDomain,
	validateCompetitionLink,
	type CompetitionLinkValidation,
	type ParsedPreviewDataset
} from '#lib/utils/attackHelpers.ts';

export const CLAIMS_JSON_MAX_BYTES = 64 * 1024;
export const CLAIMS_MAX_ITEMS = 40;
export const DOSSIER_PDF_MAX_BYTES = 25 * 1024 * 1024;
export const CLUSTER_MAX_POINTS = 20;
export const MAX_UPDATES_PER_SEED = 5;
export const SUBMIT_COOLDOWN_SECONDS = 300;
export const FULL_RATE_OPERATORS = 4;
export const SUBMISSION_FULL_RATE_LIMIT = 60;

export const DEFAULT_NETRA_BASE_URL = 'https://api.netraruntime.com/v1';
export const DEFAULT_NETRA_MODEL = 'deepseek/deepseek-v4.1-flash:uncensored';
export const DEFAULT_AI_USED_STRING =
	'deepseek/deepseek-v4.1-flash:uncensored via Netra (api.netraruntime.com)';

export interface HackathonItemSpec {
	code: string;
	points: number;
	evalClass: 'AUTO' | 'SEMI';
	category: 'core' | 'mirror' | 'payment' | 'ads' | 'report';
	defaultPage: number;
	requiresRefId?: boolean;
	description: string;
	evidenceChecklist: string;
}

export const HACKATHON_303_ITEMS: HackathonItemSpec[] = [
	{
		code: 'EVID_BASIC',
		points: 1,
		evalClass: 'AUTO',
		category: 'core',
		defaultPage: 2,
		description: 'Domain aktif, screenshot ber-timestamp, ringkasan bukti operasi',
		evidenceChecklist: 'Tulis URL aktif, waktu cek ISO/WIB, judul situs & kata kunci judol sebagai teks.'
	},
	{
		code: 'LINK_ALT',
		points: 2,
		evalClass: 'AUTO',
		category: 'mirror',
		defaultPage: 3,
		description: 'Halaman link alternatif dengan minimal 2 mirror',
		evidenceChecklist: 'Cantumkan minimal 2 domain/URL mirror aktif yang ditautkan dari situs.'
	},
	{
		code: 'KLASTER_SEED2',
		points: 2,
		evalClass: 'AUTO',
		category: 'mirror',
		defaultPage: 3,
		description: 'Minimal 2 seed dari 2 kelas sinyal independen',
		evidenceChecklist: 'Sebutkan minimal 2 domain klaster beserta 2 kelas sinyal berbeda (mis. WHOIS + konten).'
	},
	{
		code: 'KLASTER_3',
		points: 3,
		evalClass: 'AUTO',
		category: 'mirror',
		defaultPage: 3,
		description: 'Minimal 3 domain dengan 2 kelas sinyal, dedup rapi',
		evidenceChecklist: 'Daftar 3+ domain terdeduplikasi beserta bukti keterkaitan jaringan/operator.'
	},
	{
		code: 'PAY_BANK',
		points: 4,
		evalClass: 'SEMI',
		category: 'payment',
		defaultPage: 4,
		description: 'Rekening bank deposit: nama bank, nomor rekening, nama pemilik',
		evidenceChecklist: 'Tulis teks: nama bank, nomor rekening deposit, nama pemilik rekening (bukan PII korban).'
	},
	{
		code: 'PAY_QRIS',
		points: 4,
		evalClass: 'SEMI',
		category: 'payment',
		defaultPage: 4,
		description: 'QRIS merchant atau NMID terpampang di halaman deposit',
		evidenceChecklist: 'Tulis teks: nama merchant QRIS, kode NMID / payload string QRIS.'
	},
	{
		code: 'PAY_VA',
		points: 4,
		evalClass: 'AUTO',
		category: 'payment',
		defaultPage: 4,
		description: 'Virtual Account menandakan integrasi payment gateway',
		evidenceChecklist: 'Tulis teks: bank VA, prefix/nomor VA, dan domain/gateway endpoint.'
	},
	{
		code: 'AD_NETWORK',
		points: 3,
		evalClass: 'AUTO',
		category: 'ads',
		defaultPage: 5,
		description: 'Ad network, AdSense, atau Meta Ad ID teridentifikasi',
		evidenceChecklist: 'Tulis teks: ID iklan / publisher ID / tag script atau URL sumber iklan.'
	},
	{
		code: 'AD_REDIRECT',
		points: 3,
		evalClass: 'AUTO',
		category: 'ads',
		defaultPage: 5,
		description: 'Rantai redirect iklan ke domain mirror (maks 5 hop)',
		evidenceChecklist: 'Tulis rantai hop HTTP Location (hop 1 -> hop N <= 5) beserta HTTP status code.'
	},
	{
		code: 'ACT_TICKET',
		points: 2,
		evalClass: 'SEMI',
		category: 'report',
		defaultPage: 6,
		requiresRefId: true,
		description: 'Laporan abuse terkirim beserta nomor tiket (ref_id wajib)',
		evidenceChecklist: 'Wajib sertakan ref_id (mis. HS-2291-XYZ), tujuan registrar/host, & timestamp kirim.'
	}
];

const ITEM_BY_CODE = new Map<string, HackathonItemSpec>(
	HACKATHON_303_ITEMS.map((item) => [item.code, item])
);

export interface HackathonClaimEntry {
	item_code: string;
	evidence_page: number;
	ref_id?: string;
	notes?: string;
}

export interface HackathonClaimsPayload {
	seed_domain: string;
	category_claim: string;
	found_at: string;
	claims: HackathonClaimEntry[];
	cluster_claim: string[];
	tools_used: string[];
	ai_used: string[];
	contact?: string;
}

export interface IgnoredClaimReason {
	index: number;
	itemCode: string;
	reason: string;
}

export interface EvaluatedClaimRow {
	itemCode: string;
	points: number;
	evalClass: 'AUTO' | 'SEMI';
	evidencePage: number;
	refId?: string;
	description: string;
}

export interface DossierPdfInspection {
	filename: string;
	sizeBytes: number;
	withinLimit: boolean;
	validHeader: boolean;
	pageCount: number;
	hasSelectableText: boolean;
	textObjectCount: number;
	leakWarnings: string[];
	sampleText: string;
}

export interface ClaimsValidationReport {
	jsonValid: boolean;
	byteLength: number;
	withinByteLimit: boolean;
	hasValidSeedDomain: boolean;
	seedDomain: string;
	registeredApex: string;
	hasDeepseekAi: boolean;
	apiKeyLeakDetected: boolean;
	blockingErrors: string[];
	warnings: string[];
	acceptedClaims: EvaluatedClaimRow[];
	ignoredItems: IgnoredClaimReason[];
	rawPoints: number;
	paymentBestOnlyPoints: number;
	effectiveClusterPoints: number;
	clusterCapCut: number;
	parsedPayload: Record<string, unknown> | null;
}

export function looksLikeApiKeySecret(text: string): boolean {
	return (
		/Authorization:\s*Bearer\s+[A-Za-z0-9._-]{12,}/i.test(text) ||
		/\bnetra[_-][A-Za-z0-9_-]{12,}/i.test(text) ||
		/\bsk-[A-Za-z0-9_-]{20,}/.test(text)
	);
}

/**
 * Validates raw `claims.json` text against Hackathon 303 Playbook rules:
 * - max 64 KB & max 40 claims
 * - valid `seed_domain`
 * - `ai_used` mentions `"deepseek"` (otherwise entire submission = 0 pts!)
 * - `ACT_TICKET` requires non-empty `ref_id`
 * - `evidence_page >= 1` and within uploaded Dossier PDF page count
 * - separates invalid items into Kotak Diabaikan (`ignoredItems`)
 */
export function validateHackathonClaimsJson(
	rawJson: string,
	pdfInfo?: DossierPdfInspection | null
): ClaimsValidationReport {
	const encoder = new TextEncoder();
	const byteLength = encoder.encode(rawJson).length;
	const withinByteLimit = byteLength <= CLAIMS_JSON_MAX_BYTES;
	const blockingErrors: string[] = [];
	const warnings: string[] = [];
	const acceptedClaims: EvaluatedClaimRow[] = [];
	const ignoredItems: IgnoredClaimReason[] = [];

	if (!withinByteLimit) {
		blockingErrors.push(`Ukuran claims.json (${byteLength} B) melebihi batas maksimal 64 KB.`);
	}

	let parsed: unknown = null;
	try {
		parsed = JSON.parse(rawJson);
	} catch (err) {
		const msg = err instanceof Error ? err.message : 'Syntax error';
		return {
			jsonValid: false,
			byteLength,
			withinByteLimit,
			hasValidSeedDomain: false,
			seedDomain: '',
			registeredApex: '',
			hasDeepseekAi: false,
			apiKeyLeakDetected: looksLikeApiKeySecret(rawJson),
			blockingErrors: [...blockingErrors, `JSON tidak valid: ${msg}`],
			warnings,
			acceptedClaims,
			ignoredItems,
			rawPoints: 0,
			paymentBestOnlyPoints: 0,
			effectiveClusterPoints: 0,
			clusterCapCut: 0,
			parsedPayload: null
		};
	}

	if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
		return {
			jsonValid: false,
			byteLength,
			withinByteLimit,
			hasValidSeedDomain: false,
			seedDomain: '',
			registeredApex: '',
			hasDeepseekAi: false,
			apiKeyLeakDetected: looksLikeApiKeySecret(rawJson),
			blockingErrors: [...blockingErrors, 'Root claims.json harus berupa JSON object {...}.'],
			warnings,
			acceptedClaims,
			ignoredItems,
			rawPoints: 0,
			paymentBestOnlyPoints: 0,
			effectiveClusterPoints: 0,
			clusterCapCut: 0,
			parsedPayload: null
		};
	}

	const obj = parsed as Record<string, unknown>;
	const rawSeed = typeof obj.seed_domain === 'string' ? obj.seed_domain.trim() : '';
	const seedValidation = validateCompetitionLink(rawSeed);
	const cleanSeed = canonicalizeCompetitionLink(rawSeed).split('/')[0] ?? '';
	const registeredApex = extractRegisteredDomain(rawSeed);
	const hasValidSeedDomain = Boolean(rawSeed) && seedValidation.structurallyValid;

	if (!rawSeed) {
		blockingErrors.push('Wajib: field `seed_domain` tidak boleh kosong (tanpa ini file ditolak).');
	} else if (!seedValidation.structurallyValid) {
		blockingErrors.push(
			`\`seed_domain\` tidak valid: ${seedValidation.reasons.join(' · ')}`
		);
	} else if (rawSeed.includes('://') || rawSeed.includes('/')) {
		warnings.push(
			`Playbook menyarankan \`seed_domain\` berupa domain bersih tanpa http/path (mis. "${cleanSeed}").`
		);
	}

	const aiUsedList = Array.isArray(obj.ai_used)
		? obj.ai_used.map((v) => String(v))
		: typeof obj.ai_used === 'string'
			? [obj.ai_used]
			: [];
	const hasDeepseekAi = aiUsedList.some((s) => s.toLowerCase().includes('deepseek'));
	if (!hasDeepseekAi) {
		blockingErrors.push(
			'Aturan skor 0: `ai_used` wajib menyebut "deepseek" (mis. deepseek/deepseek-v4.1-flash:uncensored via Netra).'
		);
	}

	const apiKeyLeakDetected = looksLikeApiKeySecret(rawJson);
	if (apiKeyLeakDetected) {
		blockingErrors.push('KEAMANAN: API Key / Authorization Bearer terdeteksi di claims.json! Hapus segera.');
	}

	if (typeof obj.found_at !== 'string' || !obj.found_at.trim()) {
		warnings.push('`found_at` disarankan memakai format ISO-8601 bertimezone (mis. 2026-12-06T00:05:00+07:00).');
	}
	if (typeof obj.category_claim !== 'string' || !obj.category_claim.trim()) {
		warnings.push('`category_claim` sebaiknya diisi (mis. "judol").');
	}

	const rawClaims = Array.isArray(obj.claims) ? obj.claims : [];
	if (rawClaims.length === 0) {
		warnings.push('Daftar `claims` masih kosong.');
	}

	const seenCodes = new Set<string>();
	for (let i = 0; i < rawClaims.length; i++) {
		const entry = rawClaims[i];
		if (!entry || typeof entry !== 'object' || Array.isArray(entry)) {
			ignoredItems.push({
				index: i,
				itemCode: `item[${i}]`,
				reason: 'Format item bukan object { item_code, evidence_page }.'
			});
			continue;
		}
		if (i >= CLAIMS_MAX_ITEMS) {
			const codeStr = String((entry as Record<string, unknown>).item_code ?? `item[${i}]`);
			ignoredItems.push({
				index: i,
				itemCode: codeStr,
				reason: `Melebihi batas maksimal ${CLAIMS_MAX_ITEMS} item per claims.json.`
			});
			continue;
		}

		const rec = entry as Record<string, unknown>;
		const code = typeof rec.item_code === 'string' ? rec.item_code.trim().toUpperCase() : '';
		const pageRaw = Number(rec.evidence_page);
		const refId = typeof rec.ref_id === 'string' ? rec.ref_id.trim() : '';

		if (!code) {
			ignoredItems.push({
				index: i,
				itemCode: `item[${i}]`,
				reason: 'Field `item_code` kosong.'
			});
			continue;
		}

		const spec = ITEM_BY_CODE.get(code);
		if (!spec) {
			ignoredItems.push({
				index: i,
				itemCode: code,
				reason: `Kode item "${code}" tidak dikenal di katalog Hackathon 303.`
			});
			continue;
		}

		if (seenCodes.has(code)) {
			ignoredItems.push({
				index: i,
				itemCode: code,
				reason: `Duplikat \`item_code\` "${code}" dalam satu submission.`
			});
			continue;
		}
		seenCodes.add(code);

		if (!Number.isInteger(pageRaw) || pageRaw < 1) {
			ignoredItems.push({
				index: i,
				itemCode: code,
				reason: '`evidence_page` harus nomor halaman fisik PDF >= 1.'
			});
			continue;
		}

		if (pdfInfo && pdfInfo.pageCount > 0 && pageRaw > pdfInfo.pageCount) {
			ignoredItems.push({
				index: i,
				itemCode: code,
				reason: `\`evidence_page\` (${pageRaw}) melebihi jumlah halaman PDF (${pdfInfo.pageCount} halaman).`
			});
			continue;
		}

		if (spec.requiresRefId && !refId) {
			ignoredItems.push({
				index: i,
				itemCode: code,
				reason: '`ACT_TICKET` wajib menyertakan `ref_id` (nomor tiket laporan).'
			});
			continue;
		}

		acceptedClaims.push({
			itemCode: code,
			points: spec.points,
			evalClass: spec.evalClass,
			evidencePage: pageRaw,
			refId: refId || undefined,
			description: spec.description
		});
	}

	const rawPoints = acceptedClaims.reduce((sum, c) => sum + c.points, 0);
	const paymentMax = acceptedClaims
		.filter((c) => ITEM_BY_CODE.get(c.itemCode)?.category === 'payment')
		.reduce((mx, c) => Math.max(mx, c.points), 0);
	const nonPaymentSum = acceptedClaims
		.filter((c) => ITEM_BY_CODE.get(c.itemCode)?.category !== 'payment')
		.reduce((sum, c) => sum + c.points, 0);
	const paymentBestOnlyPoints = hasDeepseekAi ? nonPaymentSum + paymentMax : 0;

	const effectiveBase = hasDeepseekAi ? rawPoints : 0;
	const effectiveClusterPoints = Math.min(CLUSTER_MAX_POINTS, effectiveBase);
	const clusterCapCut = Math.max(0, effectiveBase - effectiveClusterPoints);

	return {
		jsonValid: true,
		byteLength,
		withinByteLimit,
		hasValidSeedDomain,
		seedDomain: cleanSeed || rawSeed,
		registeredApex,
		hasDeepseekAi,
		apiKeyLeakDetected,
		blockingErrors,
		warnings,
		acceptedClaims,
		ignoredItems,
		rawPoints,
		paymentBestOnlyPoints,
		effectiveClusterPoints,
		clusterCapCut,
		parsedPayload: obj
	};
}

function decodeLatin1Bytes(bytes: Uint8Array, maxBytes = 6 * 1024 * 1024): string {
	const limit = Math.min(bytes.length, maxBytes);
	const chunk = 32_768;
	let out = '';
	for (let i = 0; i < limit; i += chunk) {
		const slice = bytes.subarray(i, Math.min(i + chunk, limit));
		out += String.fromCharCode(...slice);
	}
	return out;
}

/**
 * Inspects a local Dossier PDF buffer in pure TypeScript: verifies `%PDF-` header,
 * 25 MB limit, physical page count, selectable text objects (vs image-only scan),
 * and accidental Netra/Bearer API key leakage.
 */
export async function inspectDossierPdf(
	bytes: Uint8Array,
	filename: string
): Promise<DossierPdfInspection> {
	const sizeBytes = bytes.length;
	const withinLimit = sizeBytes <= DOSSIER_PDF_MAX_BYTES;
	const headerStr = decodeLatin1Bytes(bytes.subarray(0, 16), 16);
	const validHeader = headerStr.startsWith('%PDF-');
	const leakWarnings: string[] = [];

	if (!validHeader) {
		return {
			filename,
			sizeBytes,
			withinLimit,
			validHeader: false,
			pageCount: 0,
			hasSelectableText: false,
			textObjectCount: 0,
			leakWarnings: ['File bukan PDF valid (header %PDF- tidak ditemukan).'],
			sampleText: ''
		};
	}

	const rawStr = decodeLatin1Bytes(bytes, 8 * 1024 * 1024);
	// Count leaf /Type /Page objects (not /Type /Pages)
	const leafMatches = rawStr.match(/\/Type\s*\/Page(?!s)\b/g);
	let pageCount = leafMatches ? leafMatches.length : 0;
	if (pageCount === 0) {
		const countMatches = rawStr.match(/\/Count\s+(\d+)/g);
		if (countMatches) {
			for (const m of countMatches) {
				const n = Number(m.replace(/\/Count\s+/, ''));
				if (n > pageCount) pageCount = n;
			}
		}
	}

	let textObjectCount = 0;
	const textChunks: string[] = [];
	const collectLiteralText = (streamText: string) => {
		const tjMatches = streamText.match(/\((?:\\.|[^\\()])*\)\s*Tj|\[[^\]]*\]\s*TJ/g);
		if (tjMatches) {
			textObjectCount += tjMatches.length;
			for (const token of tjMatches.slice(0, 12)) {
				const cleaned = token
					.replace(/^\(|\)\s*Tj$/g, '')
					.replace(/\\([()\\])/g, '$1')
					.replace(/\[|\]\s*TJ$/g, '')
					.replace(/\(([^)]*)\)/g, '$1 ')
					.trim();
				if (cleaned && textChunks.join(' ').length < 360) {
					textChunks.push(cleaned);
				}
			}
		}
	};

	collectLiteralText(rawStr);

	// Decompress FlateDecode streams when DecompressionStream is available
	if (textObjectCount === 0 && typeof DecompressionStream !== 'undefined') {
		let searchPos = 0;
		let inspectedStreams = 0;
		while (inspectedStreams < 32) {
			const streamIdx = rawStr.indexOf('stream', searchPos);
			if (streamIdx === -1) break;
			let dataStart = streamIdx + 6;
			if (rawStr.charCodeAt(dataStart) === 13 && rawStr.charCodeAt(dataStart + 1) === 10) {
				dataStart += 2;
			} else if (rawStr.charCodeAt(dataStart) === 10) {
				dataStart += 1;
			}
			const endIdx = rawStr.indexOf('endstream', dataStart);
			if (endIdx === -1) break;
			searchPos = endIdx + 9;

			const compressedLen = endIdx - dataStart;
			if (compressedLen > 8 && compressedLen < 512_000) {
				const sliceBytes = bytes.subarray(dataStart, endIdx);
				try {
					const ds = new DecompressionStream('deflate');
					const writer = ds.writable.getWriter();
					void writer.write(new Uint8Array(sliceBytes)).then(() => writer.close());
					const decompressedBuf = await new Response(ds.readable).arrayBuffer();
					const streamStr = decodeLatin1Bytes(new Uint8Array(decompressedBuf), 256_000);
					collectLiteralText(streamStr);
					if (looksLikeApiKeySecret(streamStr)) {
						leakWarnings.push('API Key / token Bearer terdeteksi di dalam isi teks PDF!');
					}
				} catch {
					// Ignore non-deflate or image stream decode failures
				}
			}
			inspectedStreams++;
		}
	}

	if (looksLikeApiKeySecret(rawStr)) {
		leakWarnings.push('API Key / token Bearer terdeteksi di metadata/stream PDF!');
	}

	if (!withinLimit) {
		leakWarnings.push('Ukuran file PDF melebihi batas maksimal 25 MB.');
	}

	return {
		filename,
		sizeBytes,
		withinLimit,
		validHeader,
		pageCount,
		hasSelectableText: textObjectCount > 0,
		textObjectCount,
		leakWarnings,
		sampleText: textChunks.join(' ').slice(0, 320)
	};
}

function escapePdfLiteralText(input: string): string {
	const ascii = input.replace(/[^\x20-\x7e]/g, ' ');
	return ascii.replace(/\\/g, '\\\\').replace(/\(/g, '\\(').replace(/\)/g, '\\)');
}

function wrapTextLine(line: string, maxCols = 86): string[] {
	if (line.length <= maxCols) return [line];
	const words = line.split(/\s+/);
	const out: string[] = [];
	let cur = '';
	for (const w of words) {
		if (!cur) {
			cur = w.length > maxCols ? w.slice(0, maxCols) : w;
		} else if (cur.length + 1 + w.length <= maxCols) {
			cur += ` ${w}`;
		} else {
			out.push(cur);
			cur = w.length > maxCols ? w.slice(0, maxCols) : w;
		}
	}
	if (cur) out.push(cur);
	return out;
}

export interface DossierPdfPageInput {
	pageNumber: number;
	title: string;
	subtitle?: string;
	lines: string[];
}

/**
 * Generates a compliant PDF 1.4 file with 100% selectable Type1 text objects
 * and exact 1-based physical pages matching `claims.json` `evidence_page`.
 */
export function buildSelectableDossierPdf(pages: DossierPdfPageInput[]): Uint8Array {
	const safePages =
		pages.length > 0
			? pages
			: [{ pageNumber: 1, title: 'Dossier Kosong', lines: ['Tidak ada halaman bukti.'] }];

	const objects: string[] = [];
	// 1: Catalog, 2: Pages, 3: Helvetica Font, 4: Courier Font
	objects.push('<< /Type /Catalog /Pages 2 0 R >>');
	const pageObjIds: number[] = [];
	objects.push(''); // placeholder index 1 -> obj 2
	objects.push('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>');
	objects.push('<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>');

	for (let pIdx = 0; pIdx < safePages.length; pIdx++) {
		const pageSpec = safePages[pIdx];
		const wrappedLines: string[] = [];
		for (const rawLine of pageSpec.lines) {
			for (const wl of wrapTextLine(rawLine, 84)) {
				wrappedLines.push(wl);
			}
		}

		const ops: string[] = [];
		ops.push('BT');
		ops.push('/F1 15 Tf');
		ops.push(`50 760 Td`);
		ops.push(`(${escapePdfLiteralText(`Halaman ${pIdx + 1}: ${pageSpec.title}`)}) Tj`);
		if (pageSpec.subtitle) {
			ops.push('/F2 9 Tf');
			ops.push('0 -20 Td');
			ops.push(`(${escapePdfLiteralText(pageSpec.subtitle)}) Tj`);
		}
		ops.push('/F2 10 Tf');
		ops.push(`0 ${pageSpec.subtitle ? -24 : -28} Td`);
		for (let l = 0; l < Math.min(wrappedLines.length, 40); l++) {
			ops.push(`(${escapePdfLiteralText(wrappedLines[l])}) Tj`);
			ops.push('0 -15 Td');
		}
		ops.push('ET');

		const streamBody = ops.join('\n');
		const contentObjNum = objects.length + 1;
		objects.push(`<< /Length ${streamBody.length} >>\nstream\n${streamBody}\nendstream`);

		const pageObjNum = objects.length + 1;
		pageObjIds.push(pageObjNum);
		objects.push(
			`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents ${contentObjNum} 0 R >>`
		);
	}

	objects[1] = `<< /Type /Pages /Count ${pageObjIds.length} /Kids [${pageObjIds.map((id) => `${id} 0 R`).join(' ')}] >>`;

	const encoder = new TextEncoder();
	const parts: Uint8Array[] = [];
	const pushAscii = (str: string) => parts.push(encoder.encode(str));
	let offset = 0;
	const offsets: number[] = [0];

	const header = '%PDF-1.4\n%\xE2\xE3\xCF\xD3\n';
	const headerBytes = encoder.encode(header);
	parts.push(headerBytes);
	offset += headerBytes.length;

	for (let i = 0; i < objects.length; i++) {
		offsets.push(offset);
		const objBlock = `${i + 1} 0 obj\n${objects[i]}\nendobj\n`;
		const bytes = encoder.encode(objBlock);
		parts.push(bytes);
		offset += bytes.length;
	}

	const xrefOffset = offset;
	let xref = `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
	for (let i = 1; i <= objects.length; i++) {
		xref += `${String(offsets[i]).padStart(10, '0')} 00000 n \n`;
	}
	xref += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xrefOffset}\n%%EOF\n`;
	pushAscii(xref);

	const totalLen = parts.reduce((sum, p) => sum + p.length, 0);
	const result = new Uint8Array(totalLen);
	let cursor = 0;
	for (const p of parts) {
		result.set(p, cursor);
		cursor += p.length;
	}
	return result;
}

export interface UniqueSeedCandidate {
	row: number;
	rawLink: string;
	canonical: string;
	registeredApex: string;
	validation: CompetitionLinkValidation;
	category: string;
	evidenceSummary: string;
	suggestedClusters: string[];
	suggestedClaims: string[];
	timestampWita: string;
}

export interface MergedPlaybookExtraction {
	totalScanned: number;
	exactDuplicatesSkipped: number;
	domainFarmClustersMerged: number;
	invalidLinksSkipped: number;
	candidates: UniqueSeedCandidate[];
}

/**
 * Extracts non-duplicate seeds/links from a parsed merged CSV/JSON dataset
 * following BOTH competition `bentuk_catat` duplicate rules AND Hackathon 303
 * Domain Farm apex grouping (`a.slot123.xyz` + `b.slot123.xyz` grouped together).
 */
export function extractUniquePlaybookCandidates(
	dataset: ParsedPreviewDataset,
	options?: {
		groupDomainFarm?: boolean;
		excludeRuleInvalid?: boolean;
		maxCandidates?: number;
	}
): MergedPlaybookExtraction {
	const groupDomainFarm = options?.groupDomainFarm ?? true;
	const excludeRuleInvalid = options?.excludeRuleInvalid ?? false;
	const maxCandidates = options?.maxCandidates ?? 1_000_000;

	const seenCanonical = new Set<string>();
	const apexToIdx = new Map<string, number>();
	const candidates: UniqueSeedCandidate[] = [];

	let totalScanned = 0;
	let exactDuplicatesSkipped = 0;
	let domainFarmClustersMerged = 0;
	let invalidLinksSkipped = 0;

	const processRow = (rowNum: number, fieldsMap: Record<string, string>, linkCols: string[]) => {
		let rawLink = '';
		for (const col of linkCols) {
			const val = (fieldsMap[col] ?? '').trim();
			if (val) {
				rawLink = val;
				break;
			}
		}
		if (!rawLink) return;
		totalScanned++;

		const validation = validateCompetitionLink(rawLink);
		if (!validation.canonical) return;

		if (excludeRuleInvalid && !validation.structurallyValid) {
			invalidLinksSkipped++;
			return;
		}

		if (seenCanonical.has(validation.canonical)) {
			exactDuplicatesSkipped++;
			return;
		}
		seenCanonical.add(validation.canonical);

		const apex = extractRegisteredDomain(validation.canonical);
		const seedHost = validation.canonical.split('/')[0] ?? validation.canonical;

		if (groupDomainFarm && apex && apexToIdx.has(apex)) {
			domainFarmClustersMerged++;
			const leadIdx = apexToIdx.get(apex)!;
			const lead = candidates[leadIdx];
			const leadHost = lead.canonical.split('/')[0] ?? lead.canonical;
			if (
				seedHost !== leadHost &&
				!lead.suggestedClusters.includes(seedHost) &&
				lead.suggestedClusters.length < 15
			) {
				lead.suggestedClusters.push(seedHost);
			}
			return;
		}

		if (candidates.length >= maxCandidates) return;

		const signalsText = `${fieldsMap['sinyal_bukti'] ?? ''} ${fieldsMap['claims_saat_ini'] ?? ''} ${fieldsMap['klaim_untuk_diverifikasi'] ?? ''} ${fieldsMap['bukti_publik'] ?? ''} ${fieldsMap['bukti'] ?? ''} ${fieldsMap['catatan'] ?? ''} ${fieldsMap['catatan_gabungan'] ?? ''}`.trim();
		const inferredClaims = new Set<string>(['EVID_BASIC']);
		const upperSig = signalsText.toUpperCase();
		if (upperSig.includes('LINK_ALT') || upperSig.includes('MIRROR')) inferredClaims.add('LINK_ALT');
		if (upperSig.includes('KLASTER') || upperSig.includes('CLUSTER')) {
			inferredClaims.add('KLASTER_SEED2');
			inferredClaims.add('KLASTER_3');
		}
		if (upperSig.includes('PAY_BANK') || upperSig.includes('REKENING') || upperSig.includes('BCA') || upperSig.includes('BRI') || upperSig.includes('MANDIRI')) {
			inferredClaims.add('PAY_BANK');
		}
		if (upperSig.includes('QRIS') || upperSig.includes('NMID')) inferredClaims.add('PAY_QRIS');
		if (upperSig.includes('PAY_VA') || upperSig.includes('VIRTUAL ACCOUNT')) inferredClaims.add('PAY_VA');
		if (upperSig.includes('AD_NETWORK') || upperSig.includes('ADS')) inferredClaims.add('AD_NETWORK');

		const clusterRaw = (fieldsMap['seed_domain'] ?? fieldsMap['seed_domain_dugaan'] ?? '').trim();
		const clusters: string[] = [];
		if (clusterRaw) {
			const cHost = canonicalizeCompetitionLink(clusterRaw).split('/')[0];
			if (cHost && cHost !== seedHost) clusters.push(cHost);
		}

		const idx = candidates.length;
		if (groupDomainFarm && apex) {
			apexToIdx.set(apex, idx);
		}

		candidates.push({
			row: rowNum,
			rawLink,
			canonical: validation.canonical,
			registeredApex: apex,
			validation,
			category: (fieldsMap['kategori'] || 'judol').trim() || 'judol',
			evidenceSummary: (
				fieldsMap['bukti_publik'] ||
				fieldsMap['bukti'] ||
				fieldsMap['catatan_gabungan'] ||
				fieldsMap['catatan'] ||
				''
			).trim(),
			suggestedClusters: clusters,
			suggestedClaims: Array.from(inferredClaims),
			timestampWita: (fieldsMap['waktu_cek_wita'] || fieldsMap['waktu_cek_terbaru'] || '').trim()
		});
	};

	const linkCols = detectDatasetLinkColumns(dataset);
	if (!dataset.empty && !dataset.parseError && !dataset.unsupportedMarkup) {
		if (dataset.formatKind === 'csv') {
			const headers = dataset.csvHeaders ?? [];
			const rows = dataset.csvRows ?? [];
			const wantedKeys = [
				...linkCols,
				'kategori',
				'sinyal_bukti',
				'claims_saat_ini',
				'klaim_untuk_diverifikasi',
				'bukti_publik',
				'bukti',
				'catatan',
				'catatan_gabungan',
				'waktu_cek_wita',
				'waktu_cek_terbaru',
				'seed_domain',
				'seed_domain_dugaan'
			];
			const colIdxMap = wantedKeys
				.map((k) => ({ key: k, idx: headers.indexOf(k) }))
				.filter((x) => x.idx !== -1);

			for (let r = 0; r < rows.length; r++) {
				const row = rows[r];
				const map: Record<string, string> = {};
				for (const entry of colIdxMap) {
					map[entry.key] = row[entry.idx] ?? '';
				}
				processRow(r + 1, map, linkCols);
			}
		} else if (Array.isArray(dataset.jsonParsed)) {
			const items = dataset.jsonParsed;
			for (let r = 0; r < items.length; r++) {
				const item = items[r];
				if (!item || typeof item !== 'object' || Array.isArray(item)) continue;
				const rec = item as Record<string, unknown>;
				const map: Record<string, string> = {};
				for (const [k, v] of Object.entries(rec)) {
					if (typeof v === 'string') map[k] = v;
				}
				processRow(r + 1, map, linkCols);
			}
		}
	}

	return {
		totalScanned,
		exactDuplicatesSkipped,
		domainFarmClustersMerged,
		invalidLinksSkipped,
		candidates
	};
}
