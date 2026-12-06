export type PreprocessingSessionMode = 'editor' | 'uploader' | 'merge';
export type AttackSessionMode = PreprocessingSessionMode;

export type EditorMode = 'source' | 'split';

export type FormatKind = 'json' | 'csv';

export type FormatSelector = 'auto' | FormatKind;

export interface FormatInfo {
	kind: FormatKind;
	label: string;
	ext: 'json' | 'csv';
	mime: string;
}

export type FilePreviewKind = 'data-text';

export interface DataAnalysis {
	valid: boolean;
	formatKind: FormatKind;
	formatLabel: string;
	recordCount: number;
	fieldCount: number;
	fields: string[];
	lineCount: number;
	isBinaryLikely: boolean;
	error?: string;
}

export interface AttachedFileAnalysis extends DataAnalysis {
	inspected: boolean;
}

export interface AttachedFileItem {
	id: string;
	file: File;
	name: string;
	relativePath?: string;
	size: number;
	type: string;
	extension: string;
	sha256: string;
	addedAt: string;
	status: 'queued' | 'analyzing' | 'ready';
	previewKind: FilePreviewKind;
	previewText: string;
	previewTruncated?: boolean;
	hexPreview: string;
	analysis: AttachedFileAnalysis;
	uploadedToMedia?: boolean;
	storedRelativePath?: string;
}

export interface DroppedFileEntry {
	file: File;
	relativePath: string;
}

export interface RustHealthStatus {
	ok: boolean;
	engine: string;
	media_dir: string;
	max_concurrent_io: number;
	total_uploaded_files: number;
	total_uploaded_bytes: number;
	active_uploads: number;
}

export interface RustStoredFileMeta {
	original_name: string;
	stored_path: string;
	relative_path: string;
	client_ip: string;
	session: string;
	file_type: string;
	bytes: number;
	sha256: string;
}

export interface RustUploadSessionResponse {
	ok: boolean;
	client_ip: string;
	session: string;
	session_number: number;
}

export interface RustUploadBatchResponse {
	ok: boolean;
	client_ip: string;
	session: string;
	session_number: number;
	target_dir: string;
	type_dirs?: string[];
	uploaded_count: number;
	failed_count: number;
	total_bytes: number;
	duration_ms: number;
	throughput_mb_s: number;
	files_truncated: boolean;
	files?: RustStoredFileMeta[];
	errors: string[];
}

export interface ParallelUploadProgress {
	clientIp: string;
	session: string;
	sessionNumber: number;
	uploadedFiles: number;
	failedFiles: number;
	uploadedBytes: number;
	totalFiles: number;
	totalBytes: number;
	completedBatches: number;
	totalBatches: number;
	throughputMbS: number;
	targetDir: string;
	typeDirs: string[];
	savedPaths: string[];
	savedFiles: RustStoredFileMeta[];
	errors: string[];
	currentFileName?: string;
	currentChunk?: number;
	totalChunks?: number;
}

interface RustUploadChunkResponse {
	ok: boolean;
	completed: boolean;
	client_ip: string;
	session: string;
	session_number: number;
	chunk_index: number;
	total_chunks: number;
	chunk_bytes: number;
	total_received_bytes: number;
	target_dir: string;
	file?: RustStoredFileMeta | null;
}

export interface MediaEntryInfo {
	relative_path: string;
	filename: string;
	client_ip: string;
	session: string;
	session_number: number;
	file_type: 'csv' | 'json' | string;
	category: 'source' | 'merged' | string;
	size: number;
	modified_ms: number;
}

export interface SessionInventoryInfo {
	client_ip: string;
	session: string;
	session_number: number;
	csv_count: number;
	json_count: number;
	merged_count: number;
	total_bytes: number;
}

export interface MediaListResponse {
	ok: boolean;
	media_dir: string;
	client_ip: string;
	next_session: string;
	next_session_number: number;
	sessions: SessionInventoryInfo[];
	count: number;
	has_more: boolean;
	total_matching: number;
	csv_count: number;
	json_count: number;
	merged_count: number;
	total_bytes: number;
	entries: MediaEntryInfo[];
}

export type MergeMode = 'csv' | 'json' | 'all_to_json' | 'all_to_csv';
export type MergeScope = 'ip' | 'session' | 'all';

export interface MergeRequest {
	mode: MergeMode;
	paths?: string[];
	scope?: MergeScope;
	session?: string;
	client_ip?: string;
	output_name?: string;
	include_source?: boolean;
	deduplicate?: boolean;
	deduplicate_by_link?: boolean;
	deduplicate_domain_farm?: boolean;
	skip_invalid?: boolean;
	pretty_json?: boolean;
}

export interface DuplicateLinkSample {
	canonical: string;
	total_occurrences: number;
	first_row: number;
	duplicate_rows: number[];
	raw_examples: string[];
}

export interface MergeLinkAudit {
	checked_records: number;
	unique_links: number;
	unique_registered_domains?: number;
	duplicate_rows_found: number;
	duplicate_links_removed: number;
	domain_farm_duplicates_found?: number;
	domain_farm_removed?: number;
	invalid_rule_rows: number;
	missing_scheme_rows: number;
	sample_duplicates: DuplicateLinkSample[];
}

export interface MergeResponse {
	ok: boolean;
	mode: MergeMode | string;
	client_ip: string;
	session: string;
	output_format: 'csv' | 'json';
	stored_file: RustStoredFileMeta;
	source_file_count: number;
	merged_file_count: number;
	skipped_count: number;
	source_files: string[];
	skipped_files: string[];
	record_count: number;
	field_count: number;
	fields: string[];
	duration_ms: number;
	preview_text: string;
	preview_truncated: boolean;
	link_audit?: MergeLinkAudit;
}

export interface MediaFilePreviewResponse {
	ok: boolean;
	relative_path: string;
	filename: string;
	file_type: 'csv' | 'json';
	size: number;
	truncated: boolean;
	content: string;
}

export interface PreviewLoadProgress {
	loadedBytes: number;
	totalBytes: number;
	percent: number;
	phase: 'downloading' | 'parsing';
}

export interface DeleteMediaResponse {
	ok: boolean;
	deleted_count: number;
	deleted: string[];
	errors: string[];
}

export interface RenameMediaResponse {
	ok: boolean;
	old_relative_path: string;
	entry: MediaEntryInfo;
}

export interface UploaderAggregateAnalysis {
	fileCount: number;
	inspectedCount: number;
	totalBytes: number;
	jsonFileCount: number;
	csvFileCount: number;
	validFileCount: number;
	invalidFileCount: number;
	totalRecords: number;
	uniqueFields: string[];
	extensions: string[];
}

export interface SessionSubmissionReceipt {
	id: string;
	session: PreprocessingSessionMode;
	target: string;
	summary: string;
	digest: string;
	submittedAt: string;
}

export interface EditorPreset {
	id: string;
	label: string;
	format: FormatKind;
	description: string;
	content: string;
}

export interface SnippetButton {
	label: string;
	title: string;
	openTag: string;
	closeTag: string;
	placeholder: string;
}

export interface TextBufferMetrics {
	lineCount: number;
	wordCount: number;
	byteCount: number;
	maxLineLength: number;
}

export type LinkRuleIssueCode =
	| 'empty'
	| 'too_long'
	| 'whitespace'
	| 'bad_scheme'
	| 'missing_scheme'
	| 'has_userinfo'
	| 'has_port'
	| 'ip_or_localhost'
	| 'invalid_host';

export interface CompetitionLinkValidation {
	raw: string;
	canonical: string;
	structurallyValid: boolean;
	validForSubmit: boolean;
	hasHttpScheme: boolean;
	charLength: number;
	issues: LinkRuleIssueCode[];
	reasons: string[];
}

export interface DatasetDuplicateOccurrence {
	row: number;
	line: number;
	raw: string;
	sourceField: string;
}

export interface DatasetDuplicateGroup {
	canonical: string;
	totalCount: number;
	firstRow: number;
	firstLine: number;
	firstRaw: string;
	duplicateRows: DatasetDuplicateOccurrence[];
	truncatedDuplicatesCount: number;
}

export interface DatasetInvalidLinkSample {
	row: number;
	line: number;
	raw: string;
	canonical: string;
	reasons: string[];
}

export interface DatasetBentukCatatMismatch {
	row: number;
	line: number;
	link: string;
	expectedCanonical: string;
	actualBentukCatat: string;
}

export interface DatasetLinkAudit {
	detectedLinkColumns: string[];
	selectedColumn: string;
	totalRows: number;
	checkedRows: number;
	emptyRows: number;
	uniqueCanonicalCount: number;
	duplicateRowCount: number;
	duplicateGroupCount: number;
	invalidRuleCount: number;
	missingSchemeCount: number;
	mismatchBentukCatatCount: number;
	rejectedStatusSkippedCount: number;
	respectRejectedStatus: boolean;
	duplicateGroups: DatasetDuplicateGroup[];
	invalidSamples: DatasetInvalidLinkSample[];
	mismatchSamples: DatasetBentukCatatMismatch[];
}

export interface EditorAnalysisSnapshot {
	formatInfo: FormatInfo;
	analysis: DataAnalysis;
	metrics: TextBufferMetrics;
	sha256: string;
	isProcessing: boolean;
	linkAudit?: DatasetLinkAudit;
}

export const ALLOWED_DATA_EXTENSIONS = new Set(['csv', 'json']);

export const FORMAT_META: Record<FormatKind, { label: string; ext: 'json' | 'csv'; mime: string }> = {
	json: { label: 'JSON', ext: 'json', mime: 'application/json;charset=utf-8' },
	csv: { label: 'CSV TABLE', ext: 'csv', mime: 'text/csv;charset=utf-8' }
};

export const FORMAT_OPTIONS: { value: FormatSelector; label: string }[] = [
	{ value: 'auto', label: 'AUTO DETECT (CSV / JSON)' },
	{ value: 'json', label: 'JSON (.json)' },
	{ value: 'csv', label: 'CSV (.csv)' }
];

const JSON_SNIPPETS: SnippetButton[] = [
	{ label: '{}', title: 'Wrap or insert JSON object', openTag: '{\n  ', closeTag: '\n}', placeholder: '"key": "value"' },
	{ label: '[]', title: 'Wrap or insert JSON array', openTag: '[\n  ', closeTag: '\n]', placeholder: '{\n    "id": 1\n  }' },
	{ label: '"k":"v"', title: 'Insert key-value property', openTag: '"', closeTag: '": ""', placeholder: 'property' },
	{ label: 'true', title: 'Insert boolean true', openTag: 'true', closeTag: '', placeholder: '' },
	{ label: 'null', title: 'Insert null value', openTag: 'null', closeTag: '', placeholder: '' }
];

const CSV_SNIPPETS: SnippetButton[] = [
	{ label: 'Header Row', title: 'Insert CSV header row', openTag: 'id,name,category,status\n', closeTag: '', placeholder: '' },
	{ label: '"Quoted"', title: 'Wrap cell in CSV quotes', openTag: '"', closeTag: '"', placeholder: 'cell, value' },
	{ label: ',col', title: 'Insert comma column separator', openTag: ',', closeTag: '', placeholder: 'value' },
	{ label: '+ Row', title: 'Insert sample CSV data row', openTag: '\n1,sample,csv,active', closeTag: '', placeholder: '' }
];

export function getSnippetsForFormat(kind: FormatKind): SnippetButton[] {
	return kind === 'csv' ? CSV_SNIPPETS : JSON_SNIPPETS;
}

export function formatBytes(bytes: number): string {
	if (bytes <= 0) return '0 B';
	if (bytes < 1024) return `${bytes} B`;
	if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
	if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
	return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function getFileExtension(filename: string): string {
	const clean = filename.trim();
	const dotIdx = clean.lastIndexOf('.');
	if (dotIdx <= 0 || dotIdx === clean.length - 1) return 'NONE';
	return clean.slice(dotIdx + 1).toUpperCase().slice(0, 8);
}

export function isAllowedCsvJsonFile(filename: string): boolean {
	const ext = getFileExtension(filename).toLowerCase();
	return ALLOWED_DATA_EXTENSIONS.has(ext);
}

export function formatHexDump(bytes: Uint8Array, maxBytes = 512): string {
	const limit = Math.min(bytes.length, maxBytes);
	const lines: string[] = [];

	for (let offset = 0; offset < limit; offset += 16) {
		const slice = bytes.slice(offset, offset + 16);
		const hexParts: string[] = [];
		let ascii = '';

		for (let i = 0; i < 16; i++) {
			if (i < slice.length) {
				const b = slice[i];
				hexParts.push(b.toString(16).padStart(2, '0'));
				ascii += b >= 32 && b <= 126 ? String.fromCharCode(b) : '.';
			} else {
				hexParts.push('  ');
			}
		}

		const addr = offset.toString(16).padStart(6, '0');
		const leftHex = hexParts.slice(0, 8).join(' ');
		const rightHex = hexParts.slice(8).join(' ');
		lines.push(`${addr}  ${leftHex}  ${rightHex}  |${ascii}|`);
	}

	if (bytes.length > limit) {
		lines.push(`... (${formatBytes(bytes.length - limit)} remaining)`);
	}

	return lines.join('\n');
}

export async function readLocalFileForPreview(
	file: File,
	maxBytes = 32 * 1024 * 1024,
	options?: {
		onProgress?: (progress: PreviewLoadProgress) => void;
		signal?: AbortSignal;
	}
): Promise<{ content: string; truncated: boolean; loadedBytes: number }> {
	const targetBytes = Math.min(file.size, Math.max(1024, maxBytes));
	const truncated = file.size > maxBytes;
	const chunkSize = 512 * 1024;
	const chunks: Uint8Array[] = [];
	let offset = 0;

	options?.onProgress?.({
		loadedBytes: 0,
		totalBytes: targetBytes,
		percent: 0,
		phase: 'downloading'
	});

	while (offset < targetBytes) {
		if (options?.signal?.aborted) {
			throw new DOMException('File read aborted', 'AbortError');
		}
		const end = Math.min(targetBytes, offset + chunkSize);
		const buf = await file.slice(offset, end).arrayBuffer();
		chunks.push(new Uint8Array(buf));
		offset = end;
		const pct = targetBytes > 0 ? Math.min(95, Math.round((offset / targetBytes) * 95)) : 95;
		options?.onProgress?.({
			loadedBytes: offset,
			totalBytes: targetBytes,
			percent: pct,
			phase: 'downloading'
		});
	}

	options?.onProgress?.({
		loadedBytes: offset,
		totalBytes: targetBytes,
		percent: 98,
		phase: 'parsing'
	});

	const merged = new Uint8Array(offset);
	let writePos = 0;
	for (const part of chunks) {
		merged.set(part, writePos);
		writePos += part.byteLength;
	}
	const content = new TextDecoder('utf-8', { fatal: false }).decode(merged);

	options?.onProgress?.({
		loadedBytes: offset,
		totalBytes: targetBytes,
		percent: 100,
		phase: 'parsing'
	});

	return { content, truncated, loadedBytes: offset };
}

export async function inspectAndPrepareFile(
	file: File,
	options?: {
		maxPreviewBytes?: number;
	}
): Promise<{
	sha256: string;
	previewKind: FilePreviewKind;
	previewText: string;
	previewTruncated: boolean;
	hexPreview: string;
	analysis: AttachedFileAnalysis;
	uploadedToMedia?: boolean;
	storedRelativePath?: string;
}> {
	const maxFullHashBytes = 25 * 1024 * 1024;
	const maxTextPreviewBytes = options?.maxPreviewBytes ?? 4 * 1024 * 1024;
	const ext = getFileExtension(file.name).toLowerCase();

	let sha256 = '';
	let sampleBytes: Uint8Array;

	try {
		if (file.size <= maxFullHashBytes) {
			const fullBuffer = await file.arrayBuffer();
			sha256 = await computeSha256(fullBuffer);
			sampleBytes = new Uint8Array(fullBuffer);
		} else {
			// Sample head slice up to preview cap for huge files without exhausting browser RAM
			const headSlice = await file.slice(0, maxTextPreviewBytes).arrayBuffer();
			sampleBytes = new Uint8Array(headSlice);
			sha256 = `head:${(await computeSha256(headSlice)).slice(0, 16)}`;
		}
	} catch {
		return {
			sha256: '',
			previewKind: 'data-text',
			previewText: '',
			previewTruncated: false,
			hexPreview: '',
			analysis: {
				valid: false,
				formatKind: ext === 'csv' ? 'csv' : 'json',
				formatLabel: 'UNREADABLE',
				recordCount: 0,
				fieldCount: 0,
				fields: [],
				lineCount: 0,
				isBinaryLikely: true,
				error: 'Unable to read file bytes from disk',
				inspected: false
			}
		};
	}

	// Detect accidental binary payloads renamed to .csv or .json
	const checkLen = Math.min(sampleBytes.length, 4096);
	let suspiciousBytes = 0;
	for (let i = 0; i < checkLen; i++) {
		const b = sampleBytes[i];
		if (b === 0) {
			suspiciousBytes += 10;
			break;
		}
		if (b < 32 && b !== 9 && b !== 10 && b !== 13) {
			suspiciousBytes++;
		}
	}

	const isBinaryLikely =
		checkLen > 0 && (suspiciousBytes >= 10 || suspiciousBytes / checkLen > 0.15);
	const hexPreview = formatHexDump(sampleBytes, 512);

	if (isBinaryLikely) {
		return {
			sha256,
			previewKind: 'data-text',
			previewText: '',
			previewTruncated: false,
			hexPreview,
			analysis: {
				valid: false,
				formatKind: ext === 'csv' ? 'csv' : 'json',
				formatLabel: 'INVALID BINARY',
				recordCount: 0,
				fieldCount: 0,
				fields: [],
				lineCount: 0,
				isBinaryLikely: true,
				error: 'Binary content is not valid UTF-8 CSV or JSON',
				inspected: true
			}
		};
	}

	const previewTruncated = file.size > maxTextPreviewBytes;
	const textBytes =
		sampleBytes.length > maxTextPreviewBytes
			? sampleBytes.slice(0, maxTextPreviewBytes)
			: sampleBytes;
	const decodedPreview = new TextDecoder('utf-8', { fatal: false }).decode(textBytes);
	const analysisText =
		sampleBytes.length <= maxTextPreviewBytes
			? decodedPreview
			: new TextDecoder('utf-8', { fatal: false }).decode(sampleBytes);

	const analyzed = analyzeCsvJsonContent(analysisText, ext === 'csv' ? 'csv' : ext === 'json' ? 'json' : 'auto');
	const trimmedStart = analysisText.trimStart();
	const normalizedAnalysis: DataAnalysis =
		previewTruncated &&
		!analyzed.valid &&
		analyzed.formatKind === 'json' &&
		(trimmedStart.startsWith('{') || trimmedStart.startsWith('['))
			? {
					...analyzed,
					valid: true,
					formatLabel: 'JSON (PREVIEW)',
					error: undefined
				}
			: analyzed;

	return {
		sha256,
		previewKind: 'data-text',
		previewText: decodedPreview,
		previewTruncated,
		hexPreview,
		analysis: {
			...normalizedAnalysis,
			inspected: true
		}
	};
}

interface DropEntryLike {
	isFile: boolean;
	isDirectory: boolean;
	name: string;
	file?: (cb: (f: File) => void, err?: () => void) => void;
	createReader?: () => { readEntries: (cb: (entries: DropEntryLike[]) => void, err?: () => void) => void };
}

async function collectEntryFiles(entry: DropEntryLike, prefix = ''): Promise<DroppedFileEntry[]> {
	if (entry.isFile && typeof entry.file === 'function') {
		return new Promise((resolve) => {
			entry.file!(
				(file) => {
					const rel = prefix ? `${prefix}/${file.name}` : file.name;
					resolve([{ file, relativePath: rel }]);
				},
				() => resolve([])
			);
		});
	}
	if (entry.isDirectory && typeof entry.createReader === 'function') {
		const reader = entry.createReader();
		const allEntries: DropEntryLike[] = [];
		const readBatch = (): Promise<DropEntryLike[]> =>
			new Promise((resolve) => {
				reader.readEntries(
					(batch) => resolve(batch),
					() => resolve([])
				);
			});

		while (true) {
			const batch = await readBatch();
			if (batch.length === 0) break;
			allEntries.push(...batch);
		}

		const nextPrefix = prefix ? `${prefix}/${entry.name}` : entry.name;
		const nested = await Promise.all(
			allEntries.map((child) => collectEntryFiles(child, nextPrefix))
		);
		return nested.flat();
	}
	return [];
}

export async function extractDroppedFiles(dataTransfer: DataTransfer): Promise<DroppedFileEntry[]> {
	const items = dataTransfer.items ? Array.from(dataTransfer.items) : [];
	const entries: DropEntryLike[] = [];

	for (const item of items) {
		if (typeof item.webkitGetAsEntry === 'function') {
			const rawEntry = item.webkitGetAsEntry() as unknown as DropEntryLike | null;
			if (rawEntry) {
				entries.push(rawEntry);
			}
		}
	}

	if (entries.length > 0 && entries.some((e) => e.isDirectory)) {
		const nested = await Promise.all(entries.map((entry) => collectEntryFiles(entry)));
		const flattened = nested.flat();
		if (flattened.length > 0) return flattened;
	}

	return dataTransfer.files
		? Array.from(dataTransfer.files).map((file) => ({
				file,
				relativePath: file.webkitRelativePath || file.name
			}))
		: [];
}

export function createUploadBatches(
	items: AttachedFileItem[],
	maxFilesPerBatch = 64,
	maxBytesPerBatch = 16 * 1024 * 1024
): AttachedFileItem[][] {
	const batches: AttachedFileItem[][] = [];
	let currentBatch: AttachedFileItem[] = [];
	let currentBytes = 0;

	for (const item of items) {
		const wouldExceedFiles = currentBatch.length >= maxFilesPerBatch;
		const wouldExceedBytes =
			currentBatch.length > 0 && currentBytes + item.size > maxBytesPerBatch;

		if (wouldExceedFiles || wouldExceedBytes) {
			batches.push(currentBatch);
			currentBatch = [];
			currentBytes = 0;
		}

		currentBatch.push(item);
		currentBytes += item.size;
	}

	if (currentBatch.length > 0) {
		batches.push(currentBatch);
	}

	return batches;
}

export async function fetchRustHealth(signal?: AbortSignal): Promise<RustHealthStatus | null> {
	try {
		const res = await fetch('/api/health', { signal });
		if (!res.ok) return null;
		return (await res.json()) as RustHealthStatus;
	} catch {
		return null;
	}
}

function formatBatchHttpError(
	batchIndex: number,
	status: number,
	statusText: string,
	rawBody: string
): string {
	let detail = rawBody.trim();
	if (detail.startsWith('{')) {
		try {
			const parsed = JSON.parse(detail) as { error?: unknown; message?: unknown };
			if (typeof parsed.error === 'string' && parsed.error.trim()) {
				detail = parsed.error.trim();
			} else if (typeof parsed.message === 'string' && parsed.message.trim()) {
				detail = parsed.message.trim();
			}
		} catch {
			// Keep raw body when JSON parse fails
		}
	}

	if (!detail) {
		if (status === 502 || status === 503 || status === 504) {
			detail = 'Rust backend server is offline or unreachable';
		} else {
			detail = statusText.trim() || 'Request failed';
		}
	}

	return `Batch #${batchIndex + 1} (HTTP ${status}): ${detail.slice(0, 140)}`;
}

export async function allocateUploadSession(
	signal?: AbortSignal
): Promise<RustUploadSessionResponse> {
	const res = await fetch('/api/upload/session', {
		method: 'POST',
		signal
	});
	if (!res.ok) {
		throw new Error(await extractApiErrorMessage(res, 'Failed allocating incremental upload session'));
	}
	return (await res.json()) as RustUploadSessionResponse;
}

const CHUNKED_UPLOAD_THRESHOLD_BYTES = 16 * 1024 * 1024;
const UPLOAD_CHUNK_SIZE_BYTES = 8 * 1024 * 1024;

function makeChunkUploadId(): string {
	if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
		return crypto.randomUUID().replace(/[^a-zA-Z0-9_-]/g, '');
	}
	return `${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 12)}`;
}

function postChunkWithProgress(
	url: string,
	formData: FormData,
	chunkSize: number,
	signal: AbortSignal | undefined,
	onLoaded: (loadedBytes: number) => void
): Promise<RustUploadChunkResponse> {
	return new Promise((resolve, reject) => {
		if (signal?.aborted) {
			reject(new DOMException('Upload cancelled by user', 'AbortError'));
			return;
		}

		const xhr = new XMLHttpRequest();
		xhr.open('POST', url, true);
		xhr.responseType = 'text';

		const onAbort = () => {
			xhr.abort();
			reject(new DOMException('Upload cancelled by user', 'AbortError'));
		};
		signal?.addEventListener('abort', onAbort, { once: true });

		const cleanup = () => {
			signal?.removeEventListener('abort', onAbort);
		};

		xhr.upload.onprogress = (event) => {
			const loaded = event.lengthComputable
				? Math.min(chunkSize, event.loaded)
				: Math.min(chunkSize, event.loaded || 0);
			onLoaded(loaded);
		};

		xhr.onload = () => {
			cleanup();
			const raw = typeof xhr.responseText === 'string' ? xhr.responseText : '';
			if (xhr.status >= 200 && xhr.status < 300) {
				try {
					resolve(JSON.parse(raw) as RustUploadChunkResponse);
				} catch {
					reject(new Error(`Invalid JSON response from chunk upload (HTTP ${xhr.status})`));
				}
				return;
			}
			let detail = raw.trim();
			if (detail.startsWith('{')) {
				try {
					const parsed = JSON.parse(detail) as { error?: unknown; message?: unknown };
					if (typeof parsed.error === 'string' && parsed.error.trim()) detail = parsed.error.trim();
					else if (typeof parsed.message === 'string' && parsed.message.trim()) detail = parsed.message.trim();
				} catch {
					// keep raw
				}
			}
			reject(new Error(detail || xhr.statusText || `Chunk upload failed (HTTP ${xhr.status})`));
		};

		xhr.onerror = () => {
			cleanup();
			reject(new Error('Network error during chunk upload'));
		};

		xhr.onabort = () => {
			cleanup();
			reject(new DOMException('Upload cancelled by user', 'AbortError'));
		};

		xhr.send(formData);
	});
}

export async function uploadFilesInParallel(
	items: AttachedFileItem[],
	session?: string,
	options?: {
		concurrency?: number;
		signal?: AbortSignal;
		onProgress?: (progress: ParallelUploadProgress) => void;
	}
): Promise<ParallelUploadProgress> {
	const smallItems = items.filter((item) => item.size <= CHUNKED_UPLOAD_THRESHOLD_BYTES);
	const largeItems = items.filter((item) => item.size > CHUNKED_UPLOAD_THRESHOLD_BYTES);
	const batches = createUploadBatches(smallItems);
	const totalChunksCount = largeItems.reduce(
		(acc, item) => acc + Math.max(1, Math.ceil(item.size / UPLOAD_CHUNK_SIZE_BYTES)),
		0
	);
	const totalBatches = batches.length + totalChunksCount;
	const totalFiles = items.length;
	const totalBytes = items.reduce((acc, f) => acc + f.size, 0);
	const concurrency = Math.max(1, Math.min(options?.concurrency ?? 6, batches.length || 1));
	const startedAt = performance.now();

	let resolvedClientIp = '';
	let resolvedSession = session && /^sesi[1-9][0-9]*$/.test(session) ? session : '';
	let resolvedSessionNumber = resolvedSession ? Number(resolvedSession.slice(4)) : 0;

	if (!resolvedSession && items.length > 0) {
		const allocated = await allocateUploadSession(options?.signal);
		resolvedClientIp = allocated.client_ip;
		resolvedSession = allocated.session;
		resolvedSessionNumber = allocated.session_number;
	}

	let cursor = 0;
	let uploadedFiles = 0;
	let failedFiles = 0;
	let uploadedBytes = 0;
	let completedBatches = 0;
	let targetDir = '';
	let stoppedUnreachable = false;
	let currentFileName: string | undefined;
	let currentChunk: number | undefined;
	let currentFileTotalChunks: number | undefined;
	const typeSet = new Set<string>();
	const savedPaths: string[] = [];
	const savedFiles: RustStoredFileMeta[] = [];
	const errors: string[] = [];

	function emitProgress(inFlightBytes = 0) {
		const effectiveBytes = Math.min(totalBytes, uploadedBytes + inFlightBytes);
		const elapsedSecs = Math.max((performance.now() - startedAt) / 1000, 0.001);
		const throughputMbS = Math.round(((effectiveBytes / (1024 * 1024)) / elapsedSecs) * 100) / 100;
		options?.onProgress?.({
			clientIp: resolvedClientIp,
			session: resolvedSession,
			sessionNumber: resolvedSessionNumber,
			uploadedFiles,
			failedFiles,
			uploadedBytes: effectiveBytes,
			totalFiles,
			totalBytes,
			completedBatches,
			totalBatches,
			throughputMbS,
			targetDir,
			typeDirs: Array.from(typeSet).sort(),
			savedPaths: [...savedPaths],
			savedFiles: [...savedFiles],
			errors: [...errors],
			currentFileName,
			currentChunk,
			totalChunks: currentFileTotalChunks
		});
	}

	async function runWorker() {
		while (cursor < batches.length) {
			if (options?.signal?.aborted) {
				throw new DOMException('Upload cancelled by user', 'AbortError');
			}
			const batchIndex = cursor++;
			const batch = batches[batchIndex];
			const formData = new FormData();
			if (resolvedSession) {
				formData.append('session', resolvedSession);
			}

			for (const item of batch) {
				const sendName = item.relativePath || item.name;
				formData.append('files', item.file, sendName);
			}

			const query = new URLSearchParams();
			if (resolvedSession) {
				query.set('session', resolvedSession);
			}
			const qs = query.toString();
			let res: Response;
			try {
				res = await fetch(qs ? `/api/upload?${qs}` : '/api/upload', {
					method: 'POST',
					body: formData,
					signal: options?.signal
				});
			} catch (err) {
				if (err instanceof DOMException && err.name === 'AbortError') {
					throw err;
				}
				const msg = err instanceof Error ? err.message : 'Network error reaching Rust backend';
				failedFiles += batch.length;
				completedBatches++;
				stoppedUnreachable = true;
				cursor = batches.length;
				if (errors.length < 30) {
					errors.push(`Batch #${batchIndex + 1}: ${msg.slice(0, 140)}`);
				}
				emitProgress();
				break;
			}

			if (!res.ok) {
				const text = await res.text().catch(() => '');
				failedFiles += batch.length;
				completedBatches++;
				if (res.status === 502 || res.status === 503 || res.status === 504) {
					stoppedUnreachable = true;
					cursor = batches.length;
				}
				if (errors.length < 30) {
					errors.push(formatBatchHttpError(batchIndex, res.status, res.statusText, text));
				}
				emitProgress();
				if (stoppedUnreachable) break;
				continue;
			}

			const payload = (await res.json()) as RustUploadBatchResponse;
			if (payload.client_ip) resolvedClientIp = payload.client_ip;
			if (payload.session) resolvedSession = payload.session;
			if (payload.session_number) resolvedSessionNumber = payload.session_number;
			uploadedFiles += payload.uploaded_count;
			failedFiles += payload.failed_count;
			uploadedBytes += payload.total_bytes;
			for (const td of payload.type_dirs ?? []) {
				if (td) typeSet.add(td);
			}
			for (const fmeta of payload.files ?? []) {
				if (fmeta.file_type) typeSet.add(fmeta.file_type);
				if (fmeta.relative_path && savedPaths.length < 2000) {
					savedPaths.push(fmeta.relative_path);
				}
				if (savedFiles.length < 2000) {
					savedFiles.push(fmeta);
				}
			}
			if (payload.target_dir) {
				targetDir = payload.target_dir;
			}
			for (const err of payload.errors ?? []) {
				if (errors.length < 30) errors.push(err);
			}
			completedBatches++;
			emitProgress();
		}
	}

	if (batches.length > 0) {
		await Promise.all(Array.from({ length: concurrency }, () => runWorker()));
	}

	if (!stoppedUnreachable && largeItems.length > 0) {
		for (const item of largeItems) {
			if (options?.signal?.aborted) {
				throw new DOMException('Upload cancelled by user', 'AbortError');
			}
			const fileChunks = Math.max(1, Math.ceil(item.size / UPLOAD_CHUNK_SIZE_BYTES));
			const uploadId = makeChunkUploadId();
			const sendName = item.relativePath || item.name;
			currentFileName = item.name;
			currentFileTotalChunks = fileChunks;
			let fileFailed = false;

			for (let chunkIdx = 0; chunkIdx < fileChunks; chunkIdx += 1) {
				if (options?.signal?.aborted) {
					throw new DOMException('Upload cancelled by user', 'AbortError');
				}
				currentChunk = chunkIdx + 1;
				const start = chunkIdx * UPLOAD_CHUNK_SIZE_BYTES;
				const end = Math.min(item.size, start + UPLOAD_CHUNK_SIZE_BYTES);
				const chunkBlob = item.file.slice(start, end);
				const chunkBytes = end - start;

				const formData = new FormData();
				formData.append('chunk', chunkBlob, sendName);

				const query = new URLSearchParams();
				if (resolvedSession) query.set('session', resolvedSession);
				query.set('upload_id', uploadId);
				query.set('filename', sendName);
				query.set('chunk_index', String(chunkIdx));
				query.set('total_chunks', String(fileChunks));

				try {
					let lastEmitAt = 0;
					const payload = await postChunkWithProgress(
						`/api/upload/chunk?${query.toString()}`,
						formData,
						chunkBytes,
						options?.signal,
						(loadedBytes) => {
							const now = performance.now();
							if (now - lastEmitAt >= 120 || loadedBytes >= chunkBytes) {
								lastEmitAt = now;
								emitProgress(loadedBytes);
							}
						}
					);

					if (payload.client_ip) resolvedClientIp = payload.client_ip;
					if (payload.session) resolvedSession = payload.session;
					if (payload.session_number) resolvedSessionNumber = payload.session_number;
					if (payload.target_dir) targetDir = payload.target_dir;

					uploadedBytes += chunkBytes;
					completedBatches += 1;

					if (payload.completed && payload.file) {
						uploadedFiles += 1;
						const fmeta = payload.file;
						if (fmeta.file_type) typeSet.add(fmeta.file_type);
						if (fmeta.relative_path && savedPaths.length < 2000) {
							savedPaths.push(fmeta.relative_path);
						}
						if (savedFiles.length < 2000) {
							savedFiles.push(fmeta);
						}
					}
					emitProgress();
				} catch (err) {
					if (err instanceof DOMException && err.name === 'AbortError') {
						throw err;
					}
					fileFailed = true;
					failedFiles += 1;
					completedBatches += fileChunks - chunkIdx;
					const msg = err instanceof Error ? err.message : 'Chunk upload failed';
					if (errors.length < 30) {
						errors.push(`${item.name} (chunk ${chunkIdx + 1}/${fileChunks}): ${msg.slice(0, 140)}`);
					}
					emitProgress();
					break;
				}
			}

			if (fileFailed) continue;
		}
	}

	currentFileName = undefined;
	currentChunk = undefined;
	currentFileTotalChunks = undefined;

	if (stoppedUnreachable) {
		failedFiles = Math.max(failedFiles, totalFiles - uploadedFiles);
	}

	const elapsedSecs = Math.max((performance.now() - startedAt) / 1000, 0.001);
	return {
		clientIp: resolvedClientIp,
		session: resolvedSession,
		sessionNumber: resolvedSessionNumber,
		uploadedFiles,
		failedFiles,
		uploadedBytes,
		totalFiles,
		totalBytes,
		completedBatches,
		totalBatches,
		throughputMbS: Math.round(((uploadedBytes / (1024 * 1024)) / elapsedSecs) * 100) / 100,
		targetDir,
		typeDirs: Array.from(typeSet).sort(),
		savedPaths,
		savedFiles,
		errors
	};
}

async function extractApiErrorMessage(res: Response, fallback: string): Promise<string> {
	const raw = await res.text().catch(() => '');
	const trimmed = raw.trim();
	if (trimmed.startsWith('{')) {
		try {
			const parsed = JSON.parse(trimmed) as { error?: unknown; message?: unknown };
			if (typeof parsed.error === 'string' && parsed.error.trim()) return parsed.error.trim();
			if (typeof parsed.message === 'string' && parsed.message.trim()) return parsed.message.trim();
		} catch {
			// Fall back to raw text below
		}
	}
	if (trimmed) return trimmed.slice(0, 220);
	if (res.status === 502 || res.status === 503 || res.status === 504) {
		return 'Rust backend server is offline or unreachable';
	}
	return res.statusText || fallback;
}

export async function fetchMediaList(options?: {
	ip?: string;
	session?: string;
	type?: 'csv' | 'json' | 'merged' | 'source';
	offset?: number;
	limit?: number;
	signal?: AbortSignal;
}): Promise<MediaListResponse> {
	const params = new URLSearchParams();
	if (options?.ip) params.set('ip', options.ip);
	if (options?.session) params.set('session', options.session);
	if (options?.type) params.set('type', options.type);
	if (options?.offset !== undefined) params.set('offset', String(options.offset));
	if (options?.limit !== undefined) params.set('limit', String(options.limit));
	const qs = params.toString();
	const res = await fetch(qs ? `/api/media?${qs}` : '/api/media', {
		signal: options?.signal
	});
	if (!res.ok) {
		throw new Error(await extractApiErrorMessage(res, 'Failed fetching uploaded media list'));
	}
	return (await res.json()) as MediaListResponse;
}

export async function mergeUploadedMedia(
	request: MergeRequest,
	signal?: AbortSignal
): Promise<MergeResponse> {
	const res = await fetch('/api/merge', {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify(request),
		signal
	});
	if (!res.ok) {
		throw new Error(await extractApiErrorMessage(res, 'Failed merging uploaded files'));
	}
	return (await res.json()) as MergeResponse;
}

export async function fetchMediaFilePreviewWithProgress(
	path: string,
	maxBytes = 64 * 1024 * 1024,
	options?: {
		expectedBytes?: number;
		signal?: AbortSignal;
		onProgress?: (progress: PreviewLoadProgress) => void;
	}
): Promise<MediaFilePreviewResponse> {
	const params = new URLSearchParams({ path, max_bytes: String(maxBytes) });
	const res = await fetch(`/api/media/file?${params.toString()}`, {
		signal: options?.signal
	});
	if (!res.ok) {
		throw new Error(await extractApiErrorMessage(res, 'Failed loading media file preview'));
	}

	const rawLengthHeader = Number(res.headers.get('content-length') ?? 0);
	const hasContentEncoding = Boolean(res.headers.get('content-encoding'));
	const estimatedTotal =
		!hasContentEncoding && rawLengthHeader > 0
			? rawLengthHeader
			: options?.expectedBytes && options.expectedBytes > 0
				? Math.round(Math.min(options.expectedBytes, maxBytes) * 1.08) + 256
				: maxBytes;

	if (!res.body || !options?.onProgress) {
		options?.onProgress?.({
			loadedBytes: 0,
			totalBytes: estimatedTotal,
			percent: 50,
			phase: 'downloading'
		});
		const json = (await res.json()) as MediaFilePreviewResponse;
		options?.onProgress?.({
			loadedBytes: json.content.length,
			totalBytes: Math.max(json.content.length, estimatedTotal),
			percent: 100,
			phase: 'parsing'
		});
		return json;
	}

	const reader = res.body.getReader();
	const chunks: Uint8Array[] = [];
	let loadedBytes = 0;
	let lastEmitAt = 0;

	options.onProgress({
		loadedBytes: 0,
		totalBytes: estimatedTotal,
		percent: 2,
		phase: 'downloading'
	});

	while (true) {
		if (options?.signal?.aborted) {
			await reader.cancel().catch(() => {});
			throw new DOMException('Preview fetch aborted', 'AbortError');
		}
		const { done, value } = await reader.read();
		if (done) break;
		if (value) {
			chunks.push(value);
			loadedBytes += value.byteLength;
			const now = performance.now();
			if (now - lastEmitAt >= 24) {
				lastEmitAt = now;
				const denom = Math.max(estimatedTotal, loadedBytes);
				const pct = Math.min(95, Math.max(3, Math.round((loadedBytes / denom) * 95)));
				options.onProgress({
					loadedBytes,
					totalBytes: denom,
					percent: pct,
					phase: 'downloading'
				});
			}
		}
	}

	const finalTotal = Math.max(estimatedTotal, loadedBytes);
	options.onProgress({
		loadedBytes,
		totalBytes: finalTotal,
		percent: 97,
		phase: 'parsing'
	});

	const merged = new Uint8Array(loadedBytes);
	let offset = 0;
	for (const part of chunks) {
		merged.set(part, offset);
		offset += part.byteLength;
	}
	const decodedText = new TextDecoder('utf-8', { fatal: false }).decode(merged);
	const payload = JSON.parse(decodedText) as MediaFilePreviewResponse;

	const resolvedLoadedBytes = payload.truncated
		? Math.min(payload.size, maxBytes)
		: payload.size;
	options.onProgress({
		loadedBytes: resolvedLoadedBytes,
		totalBytes: Math.max(resolvedLoadedBytes, payload.size),
		percent: 100,
		phase: 'parsing'
	});

	return payload;
}

export async function fetchMediaFilePreview(
	path: string,
	maxBytes = 1024 * 1024,
	signal?: AbortSignal
): Promise<MediaFilePreviewResponse> {
	return fetchMediaFilePreviewWithProgress(path, maxBytes, { signal });
}

export function getMediaDownloadUrl(path: string, filename?: string): string {
	const params = new URLSearchParams({ path, download: 'true' });
	const trimmed = filename?.trim();
	if (trimmed) {
		params.set('filename', trimmed);
	}
	return `/api/media/file?${params.toString()}`;
}

export async function renameMediaFile(
	path: string,
	newName: string,
	signal?: AbortSignal
): Promise<RenameMediaResponse> {
	const res = await fetch('/api/media/rename', {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify({ path, new_name: newName }),
		signal
	});
	if (!res.ok) {
		throw new Error(await extractApiErrorMessage(res, 'Failed renaming media file'));
	}
	return (await res.json()) as RenameMediaResponse;
}

export async function deleteMediaFiles(
	paths: string[],
	signal?: AbortSignal
): Promise<DeleteMediaResponse> {
	const res = await fetch('/api/media/delete', {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify({ paths }),
		signal
	});
	if (!res.ok) {
		throw new Error(await extractApiErrorMessage(res, 'Failed deleting uploaded files'));
	}
	return (await res.json()) as DeleteMediaResponse;
}

let lastTimestampNs = 0n;

export function nextMonotonicTimestampNs(): string {
	const nowNs = BigInt(Date.now()) * 1_000_000n;
	lastTimestampNs = nowNs > lastTimestampNs ? nowNs : lastTimestampNs + 1n;
	return lastTimestampNs.toString();
}

export async function hashFilenameFromParts(
	timestamp: string | number | bigint,
	ext: 'csv' | 'json'
): Promise<string> {
	const normalizedExt = ext.trim().toLowerCase() === 'csv' ? 'csv' : 'json';
	const digest = await computeSha256(`${timestamp}:${normalizedExt}`);
	return `${digest}.${normalizedExt}`;
}

export async function generateHashedFilename(ext: 'csv' | 'json'): Promise<string> {
	return hashFilenameFromParts(nextMonotonicTimestampNs(), ext);
}

export async function resolveEditorUploadFilename(
	content: string,
	selector: FormatSelector
): Promise<{ filename: string; format: FormatInfo }> {
	const format = detectContentFormat(content, selector);
	const filename = await generateHashedFilename(format.ext);
	return { filename, format };
}

export async function uploadTextEditorPayload(
	content: string,
	selector: FormatSelector,
	signal?: AbortSignal
): Promise<{
	filename: string;
	format: FormatInfo;
	response: RustUploadBatchResponse;
}> {
	const { filename, format } = await resolveEditorUploadFilename(content, selector);
	const file = new File([content], filename, { type: format.mime });
	const formData = new FormData();
	formData.append('files', file, filename);

	const res = await fetch('/api/upload', {
		method: 'POST',
		body: formData,
		signal
	});

	if (!res.ok) {
		const text = await res.text().catch(() => '');
		throw new Error(formatBatchHttpError(0, res.status, res.statusText, text));
	}

	const response = (await res.json()) as RustUploadBatchResponse;
	if (response.uploaded_count === 0) {
		const errReason = response.errors?.[0] ?? 'Rust engine did not save editor buffer';
		throw new Error(errReason);
	}

	const storedFilename = response.files?.[0]?.relative_path?.split('/').pop() || filename;
	return { filename: storedFilename, format, response };
}

export function aggregateUploaderAnalysis(files: AttachedFileItem[]): UploaderAggregateAnalysis {
	const fieldSet = new Set<string>();
	const extSet = new Set<string>();
	let totalBytes = 0;
	let jsonFileCount = 0;
	let csvFileCount = 0;
	let validFileCount = 0;
	let invalidFileCount = 0;
	let totalRecords = 0;

	for (const item of files) {
		totalBytes += item.size;
		extSet.add(item.extension);

		const isCsv =
			item.extension === 'CSV' || item.analysis.formatKind === 'csv';
		if (isCsv) {
			csvFileCount++;
		} else {
			jsonFileCount++;
		}

		if (item.analysis.inspected) {
			if (item.analysis.valid) {
				validFileCount++;
			} else {
				invalidFileCount++;
			}
			totalRecords += item.analysis.recordCount;
			for (const field of item.analysis.fields) {
				fieldSet.add(field);
			}
		}
	}

	return {
		fileCount: files.length,
		inspectedCount: validFileCount + invalidFileCount,
		totalBytes,
		jsonFileCount,
		csvFileCount,
		validFileCount,
		invalidFileCount,
		totalRecords,
		uniqueFields: Array.from(fieldSet).slice(0, 12),
		extensions: Array.from(extSet)
	};
}

const SHA256_K = new Uint32Array([
	0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
	0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
	0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
	0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
	0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
	0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
	0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
	0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2
]);

function rotr(val: number, bits: number): number {
	return (val >>> bits) | (val << (32 - bits));
}

function sha256SyncFallback(bytes: Uint8Array): string {
	const bitLen = bytes.length * 8;
	const paddedLen = Math.ceil((bytes.length + 9) / 64) * 64;
	const padded = new Uint8Array(paddedLen);
	padded.set(bytes);
	padded[bytes.length] = 0x80;
	const view = new DataView(padded.buffer);
	view.setUint32(paddedLen - 8, Math.floor(bitLen / 0x100000000), false);
	view.setUint32(paddedLen - 4, bitLen >>> 0, false);

	let h0 = 0x6a09e667;
	let h1 = 0xbb67ae85;
	let h2 = 0x3c6ef372;
	let h3 = 0xa54ff53a;
	let h4 = 0x510e527f;
	let h5 = 0x9b05688c;
	let h6 = 0x1f83d9ab;
	let h7 = 0x5be0cd19;

	const w = new Uint32Array(64);
	for (let offset = 0; offset < paddedLen; offset += 64) {
		for (let i = 0; i < 16; i++) {
			w[i] = view.getUint32(offset + i * 4, false);
		}
		for (let i = 16; i < 64; i++) {
			const s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >>> 3);
			const s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >>> 10);
			w[i] = (w[i - 16] + s0 + w[i - 7] + s1) >>> 0;
		}

		let a = h0;
		let b = h1;
		let c = h2;
		let d = h3;
		let e = h4;
		let f = h5;
		let g = h6;
		let h = h7;

		for (let i = 0; i < 64; i++) {
			const s1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25);
			const ch = (e & f) ^ (~e & g);
			const temp1 = (h + s1 + ch + SHA256_K[i] + w[i]) >>> 0;
			const s0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22);
			const maj = (a & b) ^ (a & c) ^ (b & c);
			const temp2 = (s0 + maj) >>> 0;

			h = g;
			g = f;
			f = e;
			e = (d + temp1) >>> 0;
			d = c;
			c = b;
			b = a;
			a = (temp1 + temp2) >>> 0;
		}

		h0 = (h0 + a) >>> 0;
		h1 = (h1 + b) >>> 0;
		h2 = (h2 + c) >>> 0;
		h3 = (h3 + d) >>> 0;
		h4 = (h4 + e) >>> 0;
		h5 = (h5 + f) >>> 0;
		h6 = (h6 + g) >>> 0;
		h7 = (h7 + h) >>> 0;
	}

	return [h0, h1, h2, h3, h4, h5, h6, h7]
		.map((n) => n.toString(16).padStart(8, '0'))
		.join('');
}

export async function computeSha256(data: string | ArrayBuffer): Promise<string> {
	const bytes =
		typeof data === 'string' ? new TextEncoder().encode(data) : new Uint8Array(data);
	if (typeof crypto !== 'undefined' && crypto.subtle) {
		try {
			const copy = new Uint8Array(bytes.byteLength);
			copy.set(bytes);
			const hashBuffer = await crypto.subtle.digest('SHA-256', copy.buffer);
			return Array.from(new Uint8Array(hashBuffer))
				.map((b) => b.toString(16).padStart(2, '0'))
				.join('');
		} catch {
			// Fall back to pure-JS SHA-256 outside secure contexts
		}
	}
	return sha256SyncFallback(bytes);
}

export function stripUtf8Bom(raw: string): string {
	return raw.startsWith('\uFEFF') ? raw.slice(1) : raw;
}

export function computeTextMetrics(text: string): TextBufferMetrics {
	const len = text.length;
	if (len === 0) {
		return { lineCount: 1, wordCount: 0, byteCount: 0, maxLineLength: 0 };
	}

	let newlines = 0;
	let words = 0;
	let bytes = 0;
	let inWord = false;
	let currentLineLen = 0;
	let maxLineLen = 0;

	for (let i = 0; i < len; i++) {
		const c = text.charCodeAt(i);
		if (c === 10) {
			newlines++;
			if (currentLineLen > maxLineLen) maxLineLen = currentLineLen;
			currentLineLen = 0;
		} else if (c !== 13) {
			currentLineLen++;
		}

		const isWs = c === 32 || c === 9 || c === 10 || c === 13 || c === 11 || c === 12;
		if (isWs) {
			inWord = false;
		} else if (!inWord) {
			inWord = true;
			words++;
		}

		if (c < 0x80) {
			bytes += 1;
		} else if (c < 0x800) {
			bytes += 2;
		} else if (c >= 0xd800 && c <= 0xdbff && i + 1 < len) {
			const next = text.charCodeAt(i + 1);
			if (next >= 0xdc00 && next <= 0xdfff) {
				bytes += 4;
				i++;
				currentLineLen++;
				continue;
			}
			bytes += 3;
		} else {
			bytes += 3;
		}
	}

	if (currentLineLen > maxLineLen) maxLineLen = currentLineLen;
	return {
		lineCount: newlines + 1,
		wordCount: words,
		byteCount: bytes,
		maxLineLength: maxLineLen
	};
}

export function computeCursorLineCol(text: string, pos: number): { line: number; col: number } {
	const clamped = Math.max(0, Math.min(pos, text.length));
	const lastNl = clamped > 0 ? text.lastIndexOf('\n', clamped - 1) : -1;
	const col = clamped - lastNl;

	let line = 1;
	let searchFrom = 0;
	while (searchFrom < clamped) {
		const nl = text.indexOf('\n', searchFrom);
		if (nl === -1 || nl >= clamped) break;
		line++;
		searchFrom = nl + 1;
	}

	return { line, col };
}

export function hasNonWhitespace(text: string): boolean {
	const len = text.length;
	for (let i = 0; i < len; i++) {
		const c = text.charCodeAt(i);
		if (c !== 32 && c !== 9 && c !== 10 && c !== 13 && c !== 11 && c !== 12 && c !== 0xfeff) {
			if (c <= 127 || !/\s/.test(text[i])) return true;
		}
	}
	return false;
}

export interface LineIndexInfo {
	offsets: Int32Array;
	maxLineLength: number;
}

export function buildLineStartOffsets(text: string): LineIndexInfo {
	const len = text.length;
	let cap = Math.min(Math.max(256, Math.ceil(len / 48)), 131_072);
	let buf = new Int32Array(cap);
	let count = 0;
	let pos = 0;
	let maxLineLength = 0;

	buf[count++] = 0;
	while (true) {
		const nl = text.indexOf('\n', pos);
		if (nl === -1) break;
		const lineLen = nl > pos && text.charCodeAt(nl - 1) === 13 ? nl - pos - 1 : nl - pos;
		if (lineLen > maxLineLength) maxLineLength = lineLen;
		const nextStart = nl + 1;
		if (count >= cap) {
			const grown = new Int32Array(cap * 2);
			grown.set(buf);
			buf = grown;
			cap *= 2;
		}
		buf[count++] = nextStart;
		pos = nextStart;
	}

	const tailLen = len - pos;
	if (tailLen > maxLineLength) maxLineLength = tailLen;

	return {
		offsets: buf.subarray(0, count),
		maxLineLength
	};
}

export function findLineIndexForOffset(offsets: Int32Array, offset: number): number {
	let lo = 0;
	let hi = offsets.length - 1;
	while (lo < hi) {
		const mid = (lo + hi + 1) >> 1;
		if (offsets[mid] <= offset) {
			lo = mid;
		} else {
			hi = mid - 1;
		}
	}
	return lo;
}

function trimCsvCellRange(source: string, start: number, end: number): string {
	while (start < end) {
		const c = source.charCodeAt(start);
		if (c === 32 || c === 9 || c === 13 || c === 10 || c === 11 || c === 12) {
			start++;
		} else if (c > 127 && /\s/.test(source[start])) {
			start++;
		} else {
			break;
		}
	}
	while (end > start) {
		const c = source.charCodeAt(end - 1);
		if (c === 32 || c === 9 || c === 13 || c === 10 || c === 11 || c === 12) {
			end--;
		} else if (c > 127 && /\s/.test(source[end - 1])) {
			end--;
		} else {
			break;
		}
	}
	return start < end ? source.slice(start, end) : '';
}

export function parseCsvRows(csvText: string): string[][] {
	const stripped = stripUtf8Bom(csvText);
	let startBound = 0;
	let endBound = stripped.length;
	while (startBound < endBound && stripped.charCodeAt(startBound) <= 32) startBound++;
	while (endBound > startBound && stripped.charCodeAt(endBound - 1) <= 32) endBound--;
	if (startBound >= endBound) return [];

	const nlPos = stripped.indexOf('\n', startBound);
	const crPos = stripped.indexOf('\r', startBound);
	let headerEnd = endBound;
	if (nlPos !== -1 && nlPos < headerEnd) headerEnd = nlPos;
	if (crPos !== -1 && crPos < headerEnd) headerEnd = crPos;

	let tabCount = 0;
	let commaCount = 0;
	let semiCount = 0;
	for (let k = startBound; k < headerEnd; k++) {
		const c = stripped.charCodeAt(k);
		if (c === 9) tabCount++;
		else if (c === 44) commaCount++;
		else if (c === 59) semiCount++;
	}
	const delimCode =
		tabCount > commaCount && tabCount >= 1
			? 9
			: semiCount > commaCount && commaCount === 0
				? 59
				: 44;

	const rows: string[][] = [];
	let currentRow: string[] = [];
	let currentCell = '';
	let hasCellPrefix = false;
	let inQuotes = false;
	let i = startBound;

	const pushCell = (rawSlice: string) => {
		currentRow.push(rawSlice);
	};

	const flushRow = () => {
		for (let r = 0; r < currentRow.length; r++) {
			if (currentRow[r].length > 0) {
				rows.push(currentRow);
				break;
			}
		}
		currentRow = [];
	};

	const advanceAfterSeparator = (sepIndex: number) => {
		if (sepIndex >= endBound) {
			flushRow();
			i = endBound;
		} else if (stripped.charCodeAt(sepIndex) === delimCode) {
			i = sepIndex + 1;
		} else {
			flushRow();
			if (
				stripped.charCodeAt(sepIndex) === 13 &&
				sepIndex + 1 < endBound &&
				stripped.charCodeAt(sepIndex + 1) === 10
			) {
				i = sepIndex + 2;
			} else {
				i = sepIndex + 1;
			}
		}
	};

	while (i < endBound) {
		if (inQuotes) {
			const q = stripped.indexOf('"', i);
			if (q === -1 || q >= endBound) {
				const tail = stripped.slice(i, endBound);
				currentCell += tail.includes('\r') ? tail.replace(/\r\n?/g, '\n') : tail;
				hasCellPrefix = true;
				i = endBound;
				break;
			}
			const seg = stripped.slice(i, q);
			currentCell += seg.includes('\r') ? seg.replace(/\r\n?/g, '\n') : seg;
			hasCellPrefix = true;
			if (q + 1 < endBound && stripped.charCodeAt(q + 1) === 34) {
				currentCell += '"';
				i = q + 2;
			} else {
				inQuotes = false;
				i = q + 1;
			}
			continue;
		}

		const ch = stripped.charCodeAt(i);
		if (ch === 34) {
			inQuotes = true;
			i++;
		} else if (ch === delimCode) {
			pushCell(hasCellPrefix ? currentCell.trim() : '');
			currentCell = '';
			hasCellPrefix = false;
			i++;
		} else if (ch === 10 || ch === 13) {
			pushCell(hasCellPrefix ? currentCell.trim() : '');
			flushRow();
			currentCell = '';
			hasCellPrefix = false;
			if (ch === 13 && i + 1 < endBound && stripped.charCodeAt(i + 1) === 10) {
				i += 2;
			} else {
				i++;
			}
		} else {
			let end = i + 1;
			while (end < endBound) {
				const c = stripped.charCodeAt(end);
				if (c === delimCode || c === 10 || c === 13 || c === 34) break;
				end++;
			}
			if (end < endBound && stripped.charCodeAt(end) === 34) {
				currentCell += stripped.slice(i, end);
				hasCellPrefix = true;
				i = end;
			} else if (hasCellPrefix) {
				currentCell += stripped.slice(i, end);
				pushCell(currentCell.trim());
				currentCell = '';
				hasCellPrefix = false;
				advanceAfterSeparator(end);
			} else {
				pushCell(trimCsvCellRange(stripped, i, end));
				advanceAfterSeparator(end);
			}
		}
	}

	if (hasCellPrefix || currentCell.length > 0 || currentRow.length > 0) {
		pushCell(hasCellPrefix ? currentCell.trim() : '');
		flushRow();
	}

	return rows;
}

function isHtmlOrXmlMarkup(trimmed: string): boolean {
	return /^<(?:!doctype\b|html\b|head\b|body\b|svg\b|\?xml\b|[a-zA-Z][a-zA-Z0-9:-]*\b[^>]*>)/i.test(
		trimmed
	);
}

function extractHeadNonEmptyLines(content: string, maxLines = 8, maxScanChars = 32_768): string[] {
	const lines: string[] = [];
	const limit = Math.min(content.length, maxScanChars);
	let start = 0;

	while (start < limit && lines.length < maxLines) {
		const nl = content.indexOf('\n', start);
		const end = nl === -1 || nl > limit ? limit : nl;
		const line = content.slice(start, end).trim();
		if (line) {
			lines.push(line);
		}
		if (nl === -1 || nl >= limit) break;
		start = nl + 1;
	}

	return lines;
}

function firstNonEmptyHeadChar(content: string): string {
	for (let i = 0; i < content.length; i++) {
		const c = content.charCodeAt(i);
		if (c !== 32 && c !== 9 && c !== 10 && c !== 13 && c !== 0xfeff) {
			return content[i];
		}
	}
	return '';
}

function isLikelyCsv(content: string): boolean {
	const lines = extractHeadNonEmptyLines(stripUtf8Bom(content), 8);
	if (lines.length === 0) return false;
	if (lines[0].startsWith('{') || lines[0].startsWith('[') || isHtmlOrXmlMarkup(lines[0])) {
		return false;
	}

	const rows = parseCsvRows(lines.join('\n'));
	if (rows.length === 0) return false;
	const colCount = rows[0].length;
	if (colCount >= 2) {
		return rows.length === 1 || rows.slice(1).every((r) => r.length === colCount);
	}
	return false;
}

export function detectContentFormat(content: string, preferredHint?: string): FormatInfo {
	if (preferredHint === 'json' || preferredHint === 'csv') {
		return { kind: preferredHint, ...FORMAT_META[preferredHint] };
	}

	const firstChar = firstNonEmptyHeadChar(content);
	if (!firstChar) {
		return {
			kind: 'json',
			label: 'JSON (EMPTY)',
			ext: 'json',
			mime: FORMAT_META.json.mime
		};
	}

	if (firstChar === '{' || firstChar === '[') {
		return { kind: 'json', ...FORMAT_META.json };
	}

	const headLines = extractHeadNonEmptyLines(stripUtf8Bom(content), 8);
	if (headLines.length > 0 && isLikelyCsv(headLines.join('\n'))) {
		return { kind: 'csv', ...FORMAT_META.csv };
	}

	if (headLines.length > 0 && /[,;\t]/.test(headLines[0]) && !headLines[0].startsWith('<')) {
		return { kind: 'csv', ...FORMAT_META.csv };
	}

	return { kind: 'json', ...FORMAT_META.json };
}

export function analyzeEditorBuffer(
	content: string,
	preferredHint: FormatSelector = 'auto'
): {
	formatInfo: FormatInfo;
	analysis: DataAnalysis;
	dataset: ParsedPreviewDataset;
	metrics: TextBufferMetrics;
} {
	const clean = stripUtf8Bom(content);
	const metrics = computeTextMetrics(clean);
	const lineCount = clean === '' ? 0 : metrics.lineCount;
	const fmt = detectContentFormat(clean, preferredHint);
	const firstNonWs = clean.length === 0 ? 0 : clean.search(/\S/);
	const trimmedHead = firstNonWs === -1 ? '' : clean.slice(firstNonWs, firstNonWs + 512);
	const rawSnippet =
		content.length > MAX_PREVIEW_ERROR_SNIPPET
			? `${content.slice(0, MAX_PREVIEW_ERROR_SNIPPET)}\n... (truncated raw preview)`
			: content;

	if (!trimmedHead) {
		return {
			formatInfo: fmt,
			analysis: {
				valid: false,
				formatKind: fmt.kind,
				formatLabel: 'EMPTY BUFFER',
				recordCount: 0,
				fieldCount: 0,
				fields: [],
				lineCount: 0,
				isBinaryLikely: false,
				error: 'Buffer is empty. Enter valid JSON or CSV data.'
			},
			dataset: {
				empty: true,
				unsupportedMarkup: false,
				formatKind: fmt.kind,
				loadedRows: 0,
				loadedCols: 0,
				recoveredFromTruncated: false,
				rawSnippet: ''
			},
			metrics
		};
	}

	if (isHtmlOrXmlMarkup(trimmedHead)) {
		return {
			formatInfo: fmt,
			analysis: {
				valid: false,
				formatKind: fmt.kind,
				formatLabel: 'UNSUPPORTED FORMAT',
				recordCount: 0,
				fieldCount: 0,
				fields: [],
				lineCount,
				isBinaryLikely: false,
				error: 'Only CSV and JSON formats are allowed. HTML/XML markup is rejected.'
			},
			dataset: {
				empty: false,
				unsupportedMarkup: true,
				formatKind: fmt.kind,
				loadedRows: 0,
				loadedCols: 0,
				recoveredFromTruncated: false,
				rawSnippet
			},
			metrics
		};
	}

	const checkJson =
		preferredHint === 'json' ||
		(preferredHint === 'auto' && (trimmedHead.startsWith('{') || trimmedHead.startsWith('[')));

	if (checkJson) {
		try {
			const parsed = JSON.parse(clean) as unknown;
			if (Array.isArray(parsed)) {
				const isObjArray =
					parsed.length > 0 &&
					parsed.every((item) => item && typeof item === 'object' && !Array.isArray(item));
				const fieldSet = new Set<string>();
				for (const item of parsed.slice(0, 10)) {
					if (item && typeof item === 'object' && !Array.isArray(item)) {
						for (const key of Object.keys(item)) {
							fieldSet.add(key);
						}
					}
				}
				const colInfo = isObjArray
					? collectJsonArrayColumns(parsed as Record<string, unknown>[])
					: { cols: [], totalCols: fieldSet.size };
				return {
					formatInfo: fmt,
					analysis: {
						valid: true,
						formatKind: 'json',
						formatLabel: 'VALID JSON',
						recordCount: parsed.length,
						fieldCount: fieldSet.size,
						fields: Array.from(fieldSet).slice(0, 12),
						lineCount,
						isBinaryLikely: false
					},
					dataset: {
						empty: false,
						unsupportedMarkup: false,
						formatKind: 'json',
						loadedRows: parsed.length,
						loadedCols: colInfo.totalCols,
						recoveredFromTruncated: false,
						rawSnippet,
						jsonParsed: parsed,
						jsonIsObjArray: isObjArray,
						jsonCols: colInfo.cols,
						jsonTotalCols: colInfo.totalCols
					},
					metrics
				};
			}

			if (parsed && typeof parsed === 'object') {
				const keys = Object.keys(parsed);
				return {
					formatInfo: fmt,
					analysis: {
						valid: true,
						formatKind: 'json',
						formatLabel: 'VALID JSON',
						recordCount: 1,
						fieldCount: keys.length,
						fields: keys.slice(0, 12),
						lineCount,
						isBinaryLikely: false
					},
					dataset: {
						empty: false,
						unsupportedMarkup: false,
						formatKind: 'json',
						loadedRows: 1,
						loadedCols: keys.length,
						recoveredFromTruncated: false,
						rawSnippet,
						jsonParsed: parsed,
						jsonIsObjArray: false,
						jsonCols: keys,
						jsonTotalCols: keys.length
					},
					metrics
				};
			}

			const rootErr = 'JSON root must be an object {...} or array [...].';
			return {
				formatInfo: fmt,
				analysis: {
					valid: false,
					formatKind: 'json',
					formatLabel: 'INVALID JSON',
					recordCount: 0,
					fieldCount: 0,
					fields: [],
					lineCount,
					isBinaryLikely: false,
					error: rootErr
				},
				dataset: {
					empty: false,
					unsupportedMarkup: false,
					formatKind: 'json',
					loadedRows: 0,
					loadedCols: 0,
					recoveredFromTruncated: false,
					parseError: rootErr,
					rawSnippet
				},
				metrics
			};
		} catch (err) {
			const reason = err instanceof Error ? err.message : 'Syntax error';
			const errMsg = `Invalid JSON syntax: ${reason}`;
			return {
				formatInfo: fmt,
				analysis: {
					valid: false,
					formatKind: 'json',
					formatLabel: 'INVALID JSON',
					recordCount: 0,
					fieldCount: 0,
					fields: [],
					lineCount,
					isBinaryLikely: false,
					error: errMsg
				},
				dataset: {
					empty: false,
					unsupportedMarkup: false,
					formatKind: 'json',
					loadedRows: 0,
					loadedCols: 0,
					recoveredFromTruncated: false,
					parseError: reason,
					rawSnippet
				},
				metrics
			};
		}
	}

	if (preferredHint === 'csv' || (preferredHint === 'auto' && isLikelyCsv(clean))) {
		if (trimmedHead.startsWith('{') || trimmedHead.startsWith('[')) {
			const errMsg = 'Content looks like JSON braces rather than CSV rows.';
			return {
				formatInfo: fmt,
				analysis: {
					valid: false,
					formatKind: 'csv',
					formatLabel: 'INVALID CSV',
					recordCount: 0,
					fieldCount: 0,
					fields: [],
					lineCount,
					isBinaryLikely: false,
					error: errMsg
				},
				dataset: {
					empty: false,
					unsupportedMarkup: false,
					formatKind: 'csv',
					loadedRows: 0,
					loadedCols: 0,
					recoveredFromTruncated: false,
					parseError: errMsg,
					rawSnippet
				},
				metrics
			};
		}

		const rows = parseCsvRows(clean);
		const headers = rows[0] ?? [];
		const headLine = extractHeadNonEmptyLines(clean, 1)[0] ?? '';
		const hasDelimiter = /[,;\t]/.test(headLine);
		if (rows.length === 0 || (rows.length === 1 && !hasDelimiter) || headers.length === 0) {
			const errMsg = 'CSV requires comma/semicolon/tab delimited header columns.';
			return {
				formatInfo: fmt,
				analysis: {
					valid: false,
					formatKind: 'csv',
					formatLabel: 'INVALID CSV',
					recordCount: 0,
					fieldCount: 0,
					fields: [],
					lineCount,
					isBinaryLikely: false,
					error: errMsg
				},
				dataset: {
					empty: false,
					unsupportedMarkup: false,
					formatKind: 'csv',
					loadedRows: 0,
					loadedCols: 0,
					recoveredFromTruncated: false,
					parseError: errMsg,
					rawSnippet
				},
				metrics
			};
		}

		const bodyRows = rows.slice(1);
		return {
			formatInfo: fmt,
			analysis: {
				valid: true,
				formatKind: 'csv',
				formatLabel: 'VALID CSV',
				recordCount: bodyRows.length,
				fieldCount: headers.length,
				fields: headers.slice(0, 12),
				lineCount,
				isBinaryLikely: false
			},
			dataset: {
				empty: false,
				unsupportedMarkup: false,
				formatKind: 'csv',
				loadedRows: bodyRows.length,
				loadedCols: headers.length,
				recoveredFromTruncated: false,
				rawSnippet,
				csvHeaders: headers,
				csvRows: bodyRows
			},
			metrics
		};
	}

	const unsupportedErr = 'Only valid CSV or JSON data is allowed.';
	return {
		formatInfo: fmt,
		analysis: {
			valid: false,
			formatKind: fmt.kind,
			formatLabel: 'UNSUPPORTED FORMAT',
			recordCount: 0,
			fieldCount: 0,
			fields: [],
			lineCount,
			isBinaryLikely: false,
			error: unsupportedErr
		},
		dataset: {
			empty: false,
			unsupportedMarkup: false,
			formatKind: fmt.kind,
			loadedRows: 0,
			loadedCols: 0,
			recoveredFromTruncated: false,
			parseError: unsupportedErr,
			rawSnippet
		},
		metrics
	};
}

export function analyzeCsvJsonContent(
	content: string,
	preferredHint: FormatSelector = 'auto'
): DataAnalysis {
	return analyzeEditorBuffer(content, preferredHint).analysis;
}

export function formatContentByKind(
	content: string,
	kind: FormatKind
): { formatted: string; note: string } {
	const clean = stripUtf8Bom(content);
	if (!clean.trim()) {
		return { formatted: content, note: 'Buffer empty' };
	}

	if (kind === 'json') {
		try {
			const parsed = JSON.parse(clean);
			return {
				formatted: JSON.stringify(parsed, null, 2),
				note: 'Formatted valid JSON (2-space indent)'
			};
		} catch (err) {
			const reason = err instanceof Error ? err.message : 'Invalid JSON';
			return { formatted: content, note: `JSON syntax error: ${reason}` };
		}
	}

	const rows = parseCsvRows(clean);
	const normalized = rows
		.map((row) =>
			row
				.map((cell) => (/[",\n;]/.test(cell) ? `"${cell.replaceAll('"', '""')}"` : cell))
				.join(',')
		)
		.join('\n');
	return {
		formatted: normalized,
		note: `Normalized ${rows.length} CSV row(s)`
	};
}

export function minifyContentByKind(
	content: string,
	kind: FormatKind
): { formatted: string; note: string } {
	const clean = stripUtf8Bom(content);
	if (!clean.trim()) {
		return { formatted: content, note: 'Buffer empty' };
	}

	if (kind === 'json') {
		try {
			const parsed = JSON.parse(clean);
			return {
				formatted: JSON.stringify(parsed),
				note: 'Minified JSON payload'
			};
		} catch (err) {
			const reason = err instanceof Error ? err.message : 'Invalid JSON';
			return { formatted: content, note: `JSON syntax error: ${reason}` };
		}
	}

	const rows = parseCsvRows(clean);
	const compacted = rows
		.map((row) =>
			row
				.map((cell) => {
					const trimmedCell = cell.trim();
					return /[",\n;]/.test(trimmedCell)
						? `"${trimmedCell.replaceAll('"', '""')}"`
						: trimmedCell;
				})
				.join(',')
		)
		.join('\n');
	return {
		formatted: compacted,
		note: `Compacted ${rows.length} CSV row(s)`
	};
}

export function convertContentBetweenFormats(
	content: string,
	fromKind: FormatKind
): { ok: boolean; converted: string; targetKind: FormatKind; note: string } {
	const clean = stripUtf8Bom(content).trim();
	if (!clean) {
		return {
			ok: false,
			converted: content,
			targetKind: fromKind,
			note: 'Buffer empty'
		};
	}

	if (fromKind === 'csv') {
		const rows = parseCsvRows(clean);
		if (rows.length === 0) {
			return { ok: false, converted: content, targetKind: 'csv', note: 'No CSV rows to convert' };
		}
		const headers = rows[0];
		const records = rows.slice(1).map((row) => {
			const obj: Record<string, string> = {};
			for (let i = 0; i < headers.length; i++) {
				const key = headers[i] || `col_${i + 1}`;
				obj[key] = row[i] ?? '';
			}
			return obj;
		});
		return {
			ok: true,
			converted: JSON.stringify(records, null, 2),
			targetKind: 'json',
			note: `Converted ${records.length} CSV row(s) to JSON`
		};
	}

	try {
		const parsed = JSON.parse(clean) as unknown;
		const items = Array.isArray(parsed)
			? parsed
			: parsed && typeof parsed === 'object'
				? [parsed]
				: null;
		if (!items) {
			return {
				ok: false,
				converted: content,
				targetKind: 'json',
				note: 'JSON root must be an object or array to convert to CSV'
			};
		}

		const headers: string[] = [];
		const seenHeaders = new Set<string>();
		const rowsData: Record<string, string>[] = [];

		for (const item of items) {
			const rowObj: Record<string, string> = {};
			if (item && typeof item === 'object' && !Array.isArray(item)) {
				for (const [k, v] of Object.entries(item as Record<string, unknown>)) {
					if (!seenHeaders.has(k)) {
						seenHeaders.add(k);
						headers.push(k);
					}
					rowObj[k] =
						v === null || v === undefined
							? ''
							: typeof v === 'object'
								? JSON.stringify(v)
								: String(v);
				}
			} else {
				if (!seenHeaders.has('value')) {
					seenHeaders.add('value');
					headers.push('value');
				}
				rowObj.value = item === null || item === undefined ? '' : String(item);
			}
			rowsData.push(rowObj);
		}

		if (headers.length === 0) {
			return {
				ok: false,
				converted: content,
				targetKind: 'json',
				note: 'No object keys found to convert to CSV columns'
			};
		}

		const escapeCell = (val: string) =>
			/[",\n;\r]/.test(val) ? `"${val.replaceAll('"', '""')}"` : val;

		const lines = [
			headers.map(escapeCell).join(','),
			...rowsData.map((row) => headers.map((h) => escapeCell(row[h] ?? '')).join(','))
		];
		return {
			ok: true,
			converted: lines.join('\n'),
			targetKind: 'csv',
			note: `Converted ${rowsData.length} JSON record(s) to CSV (${headers.length} cols)`
		};
	} catch (err) {
		const reason = err instanceof Error ? err.message : 'Invalid JSON';
		return {
			ok: false,
			converted: content,
			targetKind: 'json',
			note: `JSON syntax error: ${reason}`
		};
	}
}

export function escapeHtml(raw: string): string {
	return raw
		.replaceAll('&', '&amp;')
		.replaceAll('<', '&lt;')
		.replaceAll('>', '&gt;')
		.replaceAll('"', '&quot;')
		.replaceAll("'", '&#39;');
}

export interface PreviewRenderOptions {
	rowOffset?: number;
	maxRows?: number;
	maxTreeItems?: number;
}

export interface ParsedPreviewDataset {
	empty: boolean;
	unsupportedMarkup: boolean;
	formatKind: FormatKind;
	loadedRows: number;
	loadedCols: number;
	recoveredFromTruncated: boolean;
	parseError?: string;
	rawSnippet: string;
	csvHeaders?: string[];
	csvRows?: string[][];
	jsonParsed?: unknown;
	jsonIsObjArray?: boolean;
	jsonCols?: string[];
	jsonTotalCols?: number;
}

const DEFAULT_PREVIEW_MAX_ROWS = 1000;
const DEFAULT_PREVIEW_TREE_ITEMS = 500;
const MAX_JSON_TABLE_COLS = 128;
const MAX_PREVIEW_ERROR_SNIPPET = 128 * 1024;

function prepareCsvPreviewRows(
	csv: string,
	isTruncated: boolean
): { headers: string[]; bodyAll: string[][] } {
	let sourceCsv = csv;
	if (isTruncated) {
		const lastNl = csv.lastIndexOf('\n');
		if (lastNl > 0) {
			sourceCsv = csv.slice(0, lastNl);
		}
	}
	const rows = parseCsvRows(sourceCsv);
	if (rows.length === 0) {
		return { headers: [], bodyAll: [] };
	}
	return { headers: rows[0], bodyAll: rows.slice(1) };
}

function collectJsonArrayColumns(
	items: Record<string, unknown>[]
): { cols: string[]; totalCols: number } {
	const colSet = new Set<string>();
	const len = items.length;
	const stride = len <= 50_000 ? 1 : Math.ceil(len / 20_000);
	for (let i = 0; i < len; i += stride) {
		const row = items[i];
		for (const k of Object.keys(row)) {
			colSet.add(k);
		}
	}
	// Always scan head and tail records so boundary schemas are represented
	for (let i = Math.max(0, len - 50); i < len; i++) {
		for (const k of Object.keys(items[i])) {
			colSet.add(k);
		}
	}
	const all = Array.from(colSet);
	return {
		cols: all.slice(0, MAX_JSON_TABLE_COLS),
		totalCols: all.length
	};
}

function parseJsonPreviewData(
	raw: string,
	isTruncated: boolean
): { ok: true; parsed: unknown; recoveredFromTruncated: boolean } | { ok: false; error: string; recoveredTruncated: boolean } {
	try {
		const parsed = JSON.parse(stripUtf8Bom(raw)) as unknown;
		return { ok: true, parsed, recoveredFromTruncated: false };
	} catch (err) {
		if (isTruncated) {
			const recovered = extractCompleteJsonArrayPrefix(raw);
			if (recovered && recovered.length > 0) {
				return { ok: true, parsed: recovered, recoveredFromTruncated: true };
			}
			return {
				ok: false,
				error: 'Initial preview slice truncated — load all records or Download for complete JSON.',
				recoveredTruncated: true
			};
		}
		return {
			ok: false,
			error: err instanceof Error ? err.message : 'Syntax error',
			recoveredTruncated: false
		};
	}
}

export function parsePreviewDataset(
	content: string,
	forcedFormat: FormatSelector = 'auto',
	isTruncated = false
): ParsedPreviewDataset {
	const format = detectContentFormat(content, forcedFormat);
	const cleanHead = stripUtf8Bom(content).trimStart().slice(0, 512);
	const unsupportedMarkup = cleanHead.length > 0 && isHtmlOrXmlMarkup(cleanHead);
	const rawSnippet =
		content.length > MAX_PREVIEW_ERROR_SNIPPET
			? `${content.slice(0, MAX_PREVIEW_ERROR_SNIPPET)}\n... (truncated raw preview)`
			: content;

	if (!content.trim()) {
		return {
			empty: true,
			unsupportedMarkup: false,
			formatKind: format.kind,
			loadedRows: 0,
			loadedCols: 0,
			recoveredFromTruncated: isTruncated,
			rawSnippet: ''
		};
	}

	if (unsupportedMarkup) {
		return {
			empty: false,
			unsupportedMarkup: true,
			formatKind: format.kind,
			loadedRows: 0,
			loadedCols: 0,
			recoveredFromTruncated: isTruncated,
			rawSnippet
		};
	}

	if (format.kind === 'csv') {
		const { headers, bodyAll } = prepareCsvPreviewRows(content, isTruncated);
		return {
			empty: false,
			unsupportedMarkup: false,
			formatKind: 'csv',
			loadedRows: bodyAll.length,
			loadedCols: headers.length,
			recoveredFromTruncated: isTruncated,
			rawSnippet,
			csvHeaders: headers,
			csvRows: bodyAll
		};
	}

	const parsedRes = parseJsonPreviewData(content, isTruncated);
	if (!parsedRes.ok) {
		return {
			empty: false,
			unsupportedMarkup: false,
			formatKind: 'json',
			loadedRows: 0,
			loadedCols: 0,
			recoveredFromTruncated: isTruncated || parsedRes.recoveredTruncated,
			parseError: parsedRes.error,
			rawSnippet
		};
	}

	const parsed = parsedRes.parsed;
	const isObjArray =
		Array.isArray(parsed) &&
		parsed.length > 0 &&
		parsed.every((item) => item && typeof item === 'object' && !Array.isArray(item));
	const colInfo = isObjArray
		? collectJsonArrayColumns(parsed as Record<string, unknown>[])
		: {
				cols:
					parsed && typeof parsed === 'object' && !Array.isArray(parsed)
						? Object.keys(parsed)
						: [],
				totalCols:
					parsed && typeof parsed === 'object' && !Array.isArray(parsed)
						? Object.keys(parsed).length
						: 0
			};
	const loadedRows = Array.isArray(parsed) ? parsed.length : 1;

	return {
		empty: false,
		unsupportedMarkup: false,
		formatKind: 'json',
		loadedRows,
		loadedCols: colInfo.totalCols,
		recoveredFromTruncated: isTruncated || parsedRes.recoveredFromTruncated,
		rawSnippet,
		jsonParsed: parsed,
		jsonIsObjArray: isObjArray,
		jsonCols: colInfo.cols,
		jsonTotalCols: colInfo.totalCols
	};
}

export function countLoadedPreviewRecords(
	content: string,
	formatKind: FormatKind,
	isTruncated = false
): { loadedRows: number; recoveredFromTruncated: boolean } {
	const parsed = parsePreviewDataset(content, formatKind, isTruncated);
	return {
		loadedRows: parsed.loadedRows,
		recoveredFromTruncated: parsed.recoveredFromTruncated
	};
}

function renderCsvTableFromParsed(
	headers: string[],
	bodyAll: string[][],
	isTruncated = false,
	options?: PreviewRenderOptions
): string {
	if (headers.length === 0) {
		return '<p class="empty-msg">Empty CSV dataset</p>';
	}
	const maxRows = Math.max(1, options?.maxRows ?? DEFAULT_PREVIEW_MAX_ROWS);
	const start = Math.min(Math.max(0, options?.rowOffset ?? 0), bodyAll.length);
	const end = Math.min(bodyAll.length, start + maxRows);
	const body = bodyAll.slice(start, end);

	const noteParts: string[] = [];
	if (start > 0 || end < bodyAll.length) {
		noteParts.push(`Showing rows ${start + 1}–${end} of ${bodyAll.length} loaded rows`);
	}
	if (isTruncated) {
		noteParts.push('Initial preview slice — load all records or Download for complete CSV');
	}
	const truncatedNote =
		noteParts.length > 0
			? `<div class="truncate-note">${escapeHtml(noteParts.join(' · '))}</div>`
			: '';

	const summary = `<div class="preview-header"><span class="preview-pill csv-pill">CSV TABLE</span><span class="meta-text">${bodyAll.length} data row(s)${isTruncated ? '+' : ''} · ${headers.length} column(s)</span></div>`;
	const thead = `<thead><tr><th class="row-idx">#</th>${headers.map((h) => `<th>${escapeHtml(h)}</th>`).join('')}</tr></thead>`;
	const tbody = `<tbody>${body
		.map(
			(r, idx) =>
				`<tr><td class="row-idx">${start + idx + 1}</td>${headers.map((_, colIdx) => `<td><div class="cell-clip">${escapeHtml(r[colIdx] ?? '')}</div></td>`).join('')}</tr>`
		)
		.join('')}</tbody>`;
	return `${summary}<div class="table-wrap"><table>${thead}${tbody}</table></div>${truncatedNote}`;
}

function renderJsonScalar(val: unknown): string {
	if (val === null) return '<span class="j-null">null</span>';
	if (typeof val === 'boolean') return `<span class="j-bool">${val ? 'true' : 'false'}</span>`;
	if (typeof val === 'number') return `<span class="j-num">${val}</span>`;
	if (typeof val === 'string') return `<span class="j-str">"${escapeHtml(val)}"</span>`;
	return `<span>${escapeHtml(String(val))}</span>`;
}

function renderJsonTreeNode(
	val: unknown,
	label?: string,
	depth = 0,
	maxTreeItems = DEFAULT_PREVIEW_TREE_ITEMS,
	rootArrayOffset = 0
): string {
	const keyPart =
		label !== undefined ? `<span class="j-key">${escapeHtml(label)}</span><span class="j-sep">:</span>` : '';

	if (Array.isArray(val)) {
		const start = depth === 0 ? Math.min(Math.max(0, rootArrayOffset), val.length) : 0;
		const end = Math.min(val.length, start + maxTreeItems);
		const preview = val
			.slice(start, end)
			.map((item, idx) =>
				renderJsonTreeNode(item, `[${start + idx}]`, depth + 1, maxTreeItems, 0)
			)
			.join('');
		const leadNote =
			start > 0 ? `<div class="j-leaf muted">... ${start} earlier item(s)</div>` : '';
		const tail =
			end < val.length
				? `<div class="j-leaf muted">... ${val.length - end} more item(s)</div>`
				: '';
		return `<details ${depth < 2 ? 'open' : ''} class="j-node">
			<summary class="j-summary">${keyPart}<span class="type-tag tag-arr">ARR · ${val.length}</span></summary>
			<div class="j-children">${leadNote}${preview}${tail}</div>
		</details>`;
	}

	if (val && typeof val === 'object') {
		const entries = Object.entries(val as Record<string, unknown>);
		const body = entries
			.slice(0, 120)
			.map(([k, v]) => renderJsonTreeNode(v, k, depth + 1, maxTreeItems, 0))
			.join('');
		const tail =
			entries.length > 120
				? `<div class="j-leaf muted">... ${entries.length - 120} more key(s)</div>`
				: '';
		return `<details ${depth < 2 ? 'open' : ''} class="j-node">
			<summary class="j-summary">${keyPart}<span class="type-tag tag-obj">OBJ · ${entries.length}</span></summary>
			<div class="j-children">${body}${tail}</div>
		</details>`;
	}

	return `<div class="j-leaf">${keyPart}${renderJsonScalar(val)}</div>`;
}

function renderJsonArrayTable(
	items: Record<string, unknown>[],
	options?: PreviewRenderOptions,
	precomputedCols?: { cols: string[]; totalCols: number }
): string {
	const maxRows = Math.max(1, options?.maxRows ?? DEFAULT_PREVIEW_MAX_ROWS);
	const start = Math.min(Math.max(0, options?.rowOffset ?? 0), items.length);
	const end = Math.min(items.length, start + maxRows);
	const shown = items.slice(start, end);

	let cols: string[];
	let totalColCount: number;
	if (precomputedCols) {
		const mergedSet = new Set(precomputedCols.cols);
		if (precomputedCols.totalCols > precomputedCols.cols.length) {
			for (const row of shown) {
				for (const k of Object.keys(row)) {
					if (mergedSet.size >= MAX_JSON_TABLE_COLS) break;
					mergedSet.add(k);
				}
			}
		}
		cols = Array.from(mergedSet).slice(0, MAX_JSON_TABLE_COLS);
		totalColCount = Math.max(precomputedCols.totalCols, mergedSet.size);
	} else {
		const fallback = collectJsonArrayColumns(items);
		cols = fallback.cols;
		totalColCount = fallback.totalCols;
	}
	if (cols.length === 0) return '';

	const thead = `<thead><tr><th class="row-idx">#</th>${cols.map((c) => `<th>${escapeHtml(c)}</th>`).join('')}</tr></thead>`;
	const tbody = `<tbody>${shown
		.map(
			(row, idx) =>
				`<tr><td class="row-idx">${start + idx + 1}</td>${cols
					.map((c) => {
						const cell = row[c];
						if (cell === undefined) return '<td class="muted">—</td>';
						if (typeof cell === 'object' && cell !== null) {
							return `<td class="mono-cell"><div class="cell-clip">${escapeHtml(JSON.stringify(cell))}</div></td>`;
						}
						return `<td><div class="cell-clip">${renderJsonScalar(cell)}</div></td>`;
					})
					.join('')}</tr>`
		)
		.join('')}</tbody>`;

	const notes: string[] = [];
	if (start > 0 || end < items.length) {
		notes.push(`Showing rows ${start + 1}–${end} of ${items.length} loaded record(s)`);
	}
	if (totalColCount > cols.length) {
		notes.push(`Showing first ${cols.length} of ${totalColCount} columns in table — expand the JSON tree below for all fields`);
	}
	const noteHtml =
		notes.length > 0 ? `<div class="truncate-note">${escapeHtml(notes.join(' · '))}</div>` : '';
	return `<div class="table-wrap">${`<table>${thead}${tbody}</table>`}</div>${noteHtml}`;
}

function extractCompleteJsonArrayPrefix(raw: string): unknown[] | null {
	const cleaned = stripUtf8Bom(raw).trimStart();
	if (!cleaned.startsWith('[')) return null;

	let inString = false;
	let escape = false;
	let depth = 0;
	let lastItemEnd = -1;
	let lastComma = -1;

	for (let i = 0; i < cleaned.length; i++) {
		const ch = cleaned[i];
		if (inString) {
			if (escape) {
				escape = false;
			} else if (ch === '\\') {
				escape = true;
			} else if (ch === '"') {
				inString = false;
			}
			continue;
		}

		if (ch === '"') {
			inString = true;
		} else if (ch === '{' || ch === '[') {
			depth++;
		} else if (ch === '}' || ch === ']') {
			if (ch === ']' && depth === 1) {
				try {
					const full = JSON.parse(cleaned.slice(0, i + 1)) as unknown;
					return Array.isArray(full) ? full : null;
				} catch {
					return null;
				}
			}
			depth--;
			if (depth === 1) {
				lastItemEnd = i + 1;
			} else if (depth < 1) {
				break;
			}
		} else if (ch === ',' && depth === 1) {
			lastComma = i;
		}
	}

	const cutAt = Math.max(lastItemEnd, lastComma);
	if (cutAt <= 1) return null;

	try {
		const candidate = `${cleaned.slice(0, cutAt)}]`;
		const parsed = JSON.parse(candidate) as unknown;
		return Array.isArray(parsed) ? parsed : null;
	} catch {
		return null;
	}
}

function renderJsonPayloadHtml(
	parsed: unknown,
	recoveredFromTruncated = false,
	options?: PreviewRenderOptions,
	precomputed?: { isObjArray?: boolean; cols?: string[]; totalCols?: number }
): string {
	const isObjArray =
		precomputed?.isObjArray ??
		(Array.isArray(parsed) &&
			parsed.length > 0 &&
			parsed.every((item) => item && typeof item === 'object' && !Array.isArray(item)));

	const colSuffix =
		isObjArray && precomputed?.totalCols ? ` · ${precomputed.totalCols} column(s)` : '';
	const summaryText = Array.isArray(parsed)
		? `ARRAY · ${parsed.length}${recoveredFromTruncated ? '+' : ''} record(s)${colSuffix}`
		: typeof parsed === 'object' && parsed !== null
			? `OBJECT · ${Object.keys(parsed).length} key(s)`
			: typeof parsed;

	const tableBlock = isObjArray
		? renderJsonArrayTable(
				parsed as Record<string, unknown>[],
				options,
				precomputed?.cols
					? {
							cols: precomputed.cols,
							totalCols: precomputed.totalCols ?? precomputed.cols.length
						}
					: undefined
			)
		: '';
	const maxTreeItems = Math.max(1, options?.maxTreeItems ?? DEFAULT_PREVIEW_TREE_ITEMS);
	const rootOffset = Math.max(0, options?.rowOffset ?? 0);
	const treeHtml = renderJsonTreeNode(parsed, undefined, 0, maxTreeItems, rootOffset);

	const pillLabel = recoveredFromTruncated ? 'TRUNCATED PREVIEW' : 'VALID JSON';
	const pillClass = recoveredFromTruncated ? 'csv-pill' : 'json-pill';
	const header = `<div class="preview-header"><span class="preview-pill ${pillClass}">${pillLabel}</span><span class="meta-text">${summaryText}</span></div>`;
	const truncatedNote = recoveredFromTruncated
		? `<div class="truncate-note">Loaded ${Array.isArray(parsed) ? parsed.length : 1} complete record(s) from initial preview slice — load all records or Download for the complete JSON file.</div>`
		: '';

	if (tableBlock) {
		return `${header}${tableBlock}${truncatedNote}<details class="raw-tree-toggle"><summary class="meta-text">Inspect Interactive JSON Tree</summary><div class="tree-box">${treeHtml}</div></details>`;
	}
	return `${header}<div class="tree-box">${treeHtml}</div>${truncatedNote}`;
}

function buildPreviewThemeCss(darkCanvas: boolean): string {
	const themeBg = darkCanvas ? '#081022' : '#ffffff';
	const themeFg = darkCanvas ? '#e2e8f0' : '#0f172a';
	const mutedFg = darkCanvas ? '#94a3b8' : '#64748b';
	const accentBlue = darkCanvas ? '#38bdf8' : '#0284c7';
	const accentGreen = darkCanvas ? '#34d399' : '#059669';
	const surface = darkCanvas ? '#0f1b33' : '#f8fafc';
	const zebra = darkCanvas ? 'rgba(30, 41, 59, 0.35)' : '#f8fafc';
	const border = darkCanvas ? 'rgba(148, 163, 184, 0.18)' : '#e2e8f0';

	return `<style>
		*, *::before, *::after { box-sizing: border-box; }
		html, body {
			margin: 0;
			padding: 12px;
			color-scheme: ${darkCanvas ? 'dark' : 'light'};
			background: ${themeBg};
			color: ${themeFg};
			font-family: 'Plus Jakarta Sans', system-ui, -apple-system, 'Segoe UI', sans-serif;
			font-size: 13px;
			line-height: 1.5;
			overflow-wrap: break-word;
			word-break: normal;
		}
		* {
			scrollbar-width: thin;
			scrollbar-color: ${darkCanvas ? 'rgba(148, 163, 184, 0.35) transparent' : '#cbd5e1 transparent'};
		}
		.preview-header {
			display: flex;
			align-items: center;
			flex-wrap: wrap;
			gap: 8px;
			margin-bottom: 10px;
		}
		.preview-pill {
			display: inline-flex;
			align-items: center;
			padding: 3px 10px;
			border-radius: 999px;
			font-family: 'JetBrains Mono', ui-monospace, monospace;
			font-size: 11px;
			font-weight: 700;
			border: 1px solid ${border};
			background: ${surface};
		}
		.json-pill {
			color: ${accentBlue};
			border-color: ${darkCanvas ? 'rgba(56, 189, 248, 0.38)' : 'rgba(2, 132, 199, 0.3)'};
			background: ${darkCanvas ? 'rgba(56, 189, 248, 0.12)' : '#eff6ff'};
		}
		.csv-pill {
			color: ${accentGreen};
			border-color: ${darkCanvas ? 'rgba(52, 211, 153, 0.38)' : 'rgba(5, 150, 105, 0.3)'};
			background: ${darkCanvas ? 'rgba(16, 185, 129, 0.12)' : '#ecfdf5'};
		}
		.err-pill {
			color: ${darkCanvas ? '#fda4af' : '#dc2626'};
			border-color: ${darkCanvas ? 'rgba(251, 113, 133, 0.45)' : 'rgba(220, 38, 38, 0.3)'};
			background: ${darkCanvas ? 'rgba(225, 29, 72, 0.16)' : '#fef2f2'};
		}
		.meta-text {
			font-size: 12px;
			color: ${mutedFg};
			font-weight: 500;
		}
		.err-text { color: ${darkCanvas ? '#fda4af' : '#dc2626'}; }
		.empty-msg, .muted { color: ${mutedFg}; font-family: 'JetBrains Mono', ui-monospace, monospace; }
		.table-wrap {
			width: 100%;
			max-height: clamp(200px, calc(100vh - 165px), 420px);
			overflow: auto;
			border: 1px solid ${border};
			border-radius: 10px;
			background: ${themeBg};
		}
		table {
			border-collapse: collapse;
			width: max-content;
			min-width: 100%;
			font-size: 12.5px;
		}
		th, td {
			border-bottom: 1px solid ${border};
			border-right: 1px solid ${border};
			padding: 7px 11px;
			text-align: left;
			vertical-align: top;
		}
		th:last-child, td:last-child { border-right: none; }
		tbody tr:last-child td { border-bottom: none; }
		tbody tr:nth-child(even) td { background: ${zebra}; }
		tbody tr:hover td { background: ${darkCanvas ? 'rgba(56, 189, 248, 0.08)' : '#eff6ff'}; }
		th {
			position: sticky;
			top: 0;
			z-index: 2;
			background: ${surface};
			color: ${themeFg};
			font-family: 'JetBrains Mono', ui-monospace, monospace;
			font-size: 11px;
			font-weight: 700;
			letter-spacing: 0.03em;
			white-space: nowrap;
			box-shadow: 0 1px 0 ${border};
		}
		td {
			min-width: 90px;
			max-width: 300px;
			white-space: normal;
			overflow-wrap: anywhere;
			word-break: normal;
		}
		.cell-clip {
			max-height: 96px;
			overflow-y: auto;
			padding-right: 2px;
		}
		th.row-idx,
		td.row-idx,
		tbody tr:nth-child(even) td.row-idx,
		tbody tr:hover td.row-idx {
			position: sticky;
			left: 0;
			width: 44px;
			min-width: 44px;
			max-width: 44px;
			padding: 7px 6px;
			white-space: nowrap;
			text-align: center;
			color: ${mutedFg};
			background: ${surface};
			font-family: 'JetBrains Mono', ui-monospace, monospace;
			box-shadow: 1px 0 0 ${border};
		}
		td.row-idx { z-index: 1; }
		th.row-idx { z-index: 3; box-shadow: 1px 1px 0 ${border}; }
		.mono-cell { font-family: 'JetBrains Mono', ui-monospace, monospace; font-size: 11.5px; }
		.tree-box {
			border: 1px solid ${border};
			border-radius: 10px;
			background: ${surface};
			padding: 8px 10px;
			font-family: 'JetBrains Mono', ui-monospace, monospace;
			font-size: 11.5px;
		}
		.j-node { margin: 1px 0; }
		.j-summary {
			cursor: pointer;
			list-style: none;
			display: flex;
			align-items: center;
			gap: 6px;
			padding: 2px 5px;
			border-radius: 5px;
		}
		.j-summary:hover { background: ${darkCanvas ? 'rgba(56, 189, 248, 0.1)' : '#e2e8f0'}; }
		.j-summary::before {
			content: '▸';
			font-size: 10px;
			color: ${mutedFg};
			transition: transform 120ms ease;
		}
		details[open] > .j-summary::before { transform: rotate(90deg); }
		.j-children {
			margin-left: 12px;
			padding-left: 8px;
			border-left: 1px dashed ${border};
		}
		.j-leaf {
			display: flex;
			align-items: baseline;
			flex-wrap: wrap;
			gap: 5px;
			padding: 1.5px 5px 1.5px 14px;
		}
		.j-key { color: ${accentBlue}; font-weight: 600; }
		.j-sep { color: ${mutedFg}; margin-right: 2px; }
		.j-str { color: ${darkCanvas ? '#bae6fd' : '#0369a1'}; }
		.j-num { color: ${accentGreen}; font-weight: 600; }
		.j-bool { color: ${darkCanvas ? '#fbbf24' : '#b45309'}; font-weight: 600; }
		.j-null { color: ${mutedFg}; font-style: italic; }
		.type-tag {
			padding: 1px 6px;
			border-radius: 999px;
			font-size: 10px;
			font-weight: 600;
			background: ${darkCanvas ? 'rgba(148, 163, 184, 0.14)' : '#e2e8f0'};
			color: ${mutedFg};
		}
		.raw-tree-toggle { margin-top: 8px; }
		.raw-tree-toggle > summary { cursor: pointer; margin-bottom: 6px; }
		.code-fallback {
			margin: 0;
			padding: 12px;
			border-radius: 10px;
			border: 1px solid ${border};
			background: ${surface};
			font-family: 'JetBrains Mono', ui-monospace, monospace;
			font-size: 12px;
			white-space: pre-wrap;
		}
		.truncate-note {
			margin-top: 8px;
			font-size: 11.5px;
			color: ${mutedFg};
			font-family: 'JetBrains Mono', ui-monospace, monospace;
		}
	</style>`;
}

export function renderParsedPreviewSrcDoc(
	dataset: ParsedPreviewDataset,
	darkCanvas: boolean,
	options?: PreviewRenderOptions
): string {
	const baseCss = buildPreviewThemeCss(darkCanvas);

	if (dataset.empty) {
		return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body><p class="empty-msg">Buffer empty — pick a template or enter valid JSON / CSV data.</p></body></html>`;
	}

	if (dataset.unsupportedMarkup) {
		return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body><div class="preview-header"><span class="preview-pill err-pill">UNSUPPORTED FORMAT</span><span class="meta-text err-text">Only CSV (.csv) and JSON (.json) are allowed</span></div><pre class="code-fallback">${escapeHtml(dataset.rawSnippet)}</pre></body></html>`;
	}

	if (dataset.parseError !== undefined) {
		const isCsvErr = dataset.formatKind === 'csv';
		const pillClass = dataset.recoveredFromTruncated ? 'csv-pill' : 'err-pill';
		const pillLabel = dataset.recoveredFromTruncated
			? 'TRUNCATED PREVIEW'
			: isCsvErr
				? 'INVALID CSV'
				: 'INVALID JSON';
		const msgClass = dataset.recoveredFromTruncated ? 'meta-text' : 'meta-text err-text';
		return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body><div class="preview-header"><span class="preview-pill ${pillClass}">${pillLabel}</span><span class="${msgClass}">${escapeHtml(dataset.parseError)}</span></div><pre class="code-fallback">${escapeHtml(dataset.rawSnippet)}</pre></body></html>`;
	}

	if (dataset.formatKind === 'csv') {
		const bodyHtml = renderCsvTableFromParsed(
			dataset.csvHeaders ?? [],
			dataset.csvRows ?? [],
			dataset.recoveredFromTruncated,
			options
		);
		return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body>${bodyHtml}</body></html>`;
	}

	const jsonHtml = renderJsonPayloadHtml(
		dataset.jsonParsed,
		dataset.recoveredFromTruncated,
		options,
		{
			isObjArray: dataset.jsonIsObjArray,
			cols: dataset.jsonCols,
			totalCols: dataset.jsonTotalCols
		}
	);
	return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body>${jsonHtml}</body></html>`;
}

export function buildPreviewSrcDoc(
	content: string,
	darkCanvas: boolean,
	forcedFormat: FormatSelector = 'auto',
	isTruncated = false,
	options?: PreviewRenderOptions
): string {
	const dataset = parsePreviewDataset(content, forcedFormat, isTruncated);
	return renderParsedPreviewSrcDoc(dataset, darkCanvas, options);
}

export function formatTimestamp(date = new Date()): string {
	return date.toLocaleTimeString('en-GB', {
		hour12: false,
		hour: '2-digit',
		minute: '2-digit',
		second: '2-digit'
	});
}

export const SOURCE_PLACEHOLDER =
	'Enter or paste valid JSON ({...} / [...]) or CSV (header,col1,col2) data...';

export const EDITOR_PRESETS: EditorPreset[] = [
	{
		id: 'json-payload',
		label: 'JSON Object (.json)',
		format: 'json',
		description: 'Structured JSON configuration & dataset object',
		content: `{
  "route": "/preprocessing",
  "session": "text-editor",
  "allowedFormats": ["csv", "json"],
  "storageDirs": ["media/csv", "media/json"],
  "config": {
    "theme": "cyberpunk-blue",
    "verified": true,
    "maxConcurrentIo": 128
  }
}`
	},
	{
		id: 'json-records',
		label: 'JSON Records Array (.json)',
		format: 'json',
		description: 'Array of JSON dataset records',
		content: `[
  { "id": 1, "format": "json", "target": "media/json", "status": "ready" },
  { "id": 2, "format": "csv", "target": "media/csv", "status": "ready" },
  { "id": 3, "format": "json", "target": "media/json", "status": "active" }
]`
	},
	{
		id: 'csv-table',
		label: 'CSV Table (.csv)',
		format: 'csv',
		description: 'Comma-separated tabular dataset rendered as live table',
		content: `id,endpoint,format,target_dir,status
1,/preprocessing,json,media/json,ready
2,/preprocessing,csv,media/csv,ready
3,/api/upload,json,media/json,active
4,/api/upload,csv,media/csv,active`
	}
];

export const MAX_COMPETITION_LINK_LEN = 300;

export const LINK_FIELD_PRIORITY = [
	'link',
	'url_domain',
	'url_domain_tujuan',
	'url_terbaik',
	'source_link',
	'url',
	'website',
	'bentuk_catat',
	'domain',
	'seed_domain',
	'seed_domain_dugaan'
] as const;

const LINK_PRIORITY_SET = new Set<string>(LINK_FIELD_PRIORITY);
const STATUS_FIELD_NAMES = ['status', 'status_entri', 'status_uji_buka'];

export const MULTI_LABEL_PUBLIC_SUFFIXES = new Set([
	'co.id',
	'or.id',
	'ac.id',
	'go.id',
	'net.id',
	'web.id',
	'my.id',
	'sch.id',
	'biz.id',
	'ponpes.id',
	'co.uk',
	'org.uk',
	'ac.uk',
	'gov.uk',
	'com.au',
	'net.au',
	'org.au',
	'co.jp',
	'ne.jp',
	'or.jp',
	'com.sg',
	'com.my',
	'com.br',
	'com.tw',
	'com.hk'
]);

/**
 * Extracts the registrable apex/root domain for Hackathon 303 Domain Farm rules
 * (e.g., `a.slot123.xyz` and `b.slot123.xyz` map to `slot123.xyz`).
 */
export function extractRegisteredDomain(raw: string): string {
	const canonical = canonicalizeCompetitionLink(raw);
	if (!canonical) return '';
	const slashIdx = canonical.indexOf('/');
	const hostPort = slashIdx === -1 ? canonical : canonical.slice(0, slashIdx);
	const atIdx = hostPort.lastIndexOf('@');
	const afterUser = atIdx === -1 ? hostPort : hostPort.slice(atIdx + 1);
	const colonIdx = afterUser.indexOf(':');
	const bare = colonIdx === -1 ? afterUser : afterUser.slice(0, colonIdx);
	if (isIpv4Host(bare)) return bare;
	const labels = bare.split('.').filter(Boolean);
	if (labels.length <= 2) return bare;
	const lastTwo = `${labels[labels.length - 2]}.${labels[labels.length - 1]}`;
	if (MULTI_LABEL_PUBLIC_SUFFIXES.has(lastTwo) && labels.length >= 3) {
		return `${labels[labels.length - 3]}.${lastTwo}`;
	}
	return lastTwo;
}

function stripAsciiPrefixIgnoreCase(str: string, prefix: string): string | null {
	if (str.length >= prefix.length && str.slice(0, prefix.length).toLowerCase() === prefix) {
		return str.slice(prefix.length);
	}
	return null;
}

/**
 * Normalizes a URL or domain into its canonical recorded form (`bentuk_catat`):
 * drops `http://` or `https://`, drops leading `www.`, lowercases domain only,
 * keeps path case-sensitive, drops `?query` and `#fragment`, and strips trailing `/`.
 */
export function canonicalizeCompetitionLink(raw: string): string {
	const trimmed = raw.trim();
	if (!trimmed) return '';

	const afterScheme =
		stripAsciiPrefixIgnoreCase(trimmed, 'https://') ??
		stripAsciiPrefixIgnoreCase(trimmed, 'http://') ??
		trimmed;

	const qIdx = afterScheme.indexOf('?');
	const hIdx = afterScheme.indexOf('#');
	let cutIdx = -1;
	if (qIdx !== -1 && hIdx !== -1) cutIdx = Math.min(qIdx, hIdx);
	else if (qIdx !== -1) cutIdx = qIdx;
	else if (hIdx !== -1) cutIdx = hIdx;

	const beforeQf = cutIdx === -1 ? afterScheme : afterScheme.slice(0, cutIdx);
	const slashIdx = beforeQf.indexOf('/');
	const rawHost = slashIdx === -1 ? beforeQf : beforeQf.slice(0, slashIdx);
	const rawPath = slashIdx === -1 ? '' : beforeQf.slice(slashIdx);

	const hostNoWww = stripAsciiPrefixIgnoreCase(rawHost, 'www.') ?? rawHost;
	const combined = `${hostNoWww.toLowerCase()}${rawPath}`;
	return combined.replace(/\/+$/, '');
}

function isIpv4Host(host: string): boolean {
	const parts = host.split('.');
	if (parts.length !== 4) return false;
	for (const part of parts) {
		if (!/^\d{1,3}$/.test(part)) return false;
		const n = Number(part);
		if (!Number.isInteger(n) || n < 0 || n > 255) return false;
	}
	return true;
}

/** Validates a raw link or domain against all competition entry rules. */
export function validateCompetitionLink(raw: string): CompetitionLinkValidation {
	const trimmed = raw.trim();
	const charLength = Array.from(trimmed).length;
	const canonical = canonicalizeCompetitionLink(trimmed);
	const issues: LinkRuleIssueCode[] = [];
	const reasons: string[] = [];

	if (!trimmed) {
		issues.push('empty');
		reasons.push('Link kosong');
		return {
			raw: trimmed,
			canonical: '',
			structurallyValid: false,
			validForSubmit: false,
			hasHttpScheme: false,
			charLength: 0,
			issues,
			reasons
		};
	}

	let hasHttpScheme = false;
	let afterScheme = trimmed;
	const httpsRest = stripAsciiPrefixIgnoreCase(trimmed, 'https://');
	const httpRest = httpsRest === null ? stripAsciiPrefixIgnoreCase(trimmed, 'http://') : null;
	if (httpsRest !== null) {
		hasHttpScheme = true;
		afterScheme = httpsRest;
	} else if (httpRest !== null) {
		hasHttpScheme = true;
		afterScheme = httpRest;
	} else if (
		trimmed.includes('://') ||
		/^(javascript|data|mailto|tel|ftp):/i.test(trimmed)
	) {
		issues.push('bad_scheme');
		reasons.push('Skema harus http:// atau https://');
	} else {
		issues.push('missing_scheme');
		reasons.push('Belum ada awalan http:// atau https://');
	}

	if (charLength > MAX_COMPETITION_LINK_LEN) {
		issues.push('too_long');
		reasons.push(`Melebihi batas maksimal 300 karakter (${charLength} karakter)`);
	}
	if (/\s/.test(trimmed)) {
		issues.push('whitespace');
		reasons.push('Mengandung spasi (harus satu link/domain)');
	}

	const qIdx = afterScheme.indexOf('?');
	const hIdx = afterScheme.indexOf('#');
	let cutIdx = -1;
	if (qIdx !== -1 && hIdx !== -1) cutIdx = Math.min(qIdx, hIdx);
	else if (qIdx !== -1) cutIdx = qIdx;
	else if (hIdx !== -1) cutIdx = hIdx;
	const beforeQf = cutIdx === -1 ? afterScheme : afterScheme.slice(0, cutIdx);
	const slashIdx = beforeQf.indexOf('/');
	const authority = slashIdx === -1 ? beforeQf : beforeQf.slice(0, slashIdx);

	if (authority.includes('@')) {
		issues.push('has_userinfo');
		reasons.push('Mengandung username/password (@ dilarang)');
	}
	const hostCandidate = authority.includes('@')
		? authority.slice(authority.lastIndexOf('@') + 1)
		: authority;

	if (hostCandidate.startsWith('[')) {
		issues.push('ip_or_localhost');
		reasons.push('Alamat IPv6 tidak diperbolehkan');
		if (hostCandidate.includes(']:')) {
			issues.push('has_port');
			reasons.push('Mengandung port');
		}
	} else {
		if (hostCandidate.includes(':')) {
			issues.push('has_port');
			reasons.push('Mengandung port (harus tanpa port)');
		}
		const bareHost = (
			hostCandidate.includes(':')
				? hostCandidate.slice(0, hostCandidate.indexOf(':'))
				: hostCandidate
		).toLowerCase();

		if (
			bareHost === 'localhost' ||
			bareHost.endsWith('.localhost') ||
			isIpv4Host(bareHost) ||
			/^\d+$/.test(bareHost)
		) {
			issues.push('ip_or_localhost');
			reasons.push('Alamat IP atau localhost dilarang');
		} else {
			const labels = bareHost.split('.');
			const hostOk =
				Boolean(bareHost) &&
				bareHost.includes('.') &&
				!bareHost.startsWith('.') &&
				!bareHost.endsWith('.') &&
				labels.every(
					(lbl) =>
						lbl.length > 0 &&
						!lbl.startsWith('-') &&
						!lbl.endsWith('-') &&
						/^[\p{L}\p{N}-]+$/u.test(lbl)
				);
			if (!hostOk) {
				issues.push('invalid_host');
				reasons.push('Format domain tidak valid');
			}
		}
	}

	const structuralBlockers = issues.some((code) => code !== 'missing_scheme');
	return {
		raw: trimmed,
		canonical,
		structurallyValid: !structuralBlockers,
		validForSubmit: !structuralBlockers && hasHttpScheme,
		hasHttpScheme,
		charLength,
		issues,
		reasons
	};
}

export function detectDatasetLinkColumns(dataset: ParsedPreviewDataset): string[] {
	const rawCols =
		dataset.formatKind === 'csv'
			? dataset.csvHeaders ?? []
			: dataset.jsonCols ?? [];
	const lowerMap = new Map<string, string>();
	for (const col of rawCols) {
		const k = col.trim().toLowerCase();
		if (k && !lowerMap.has(k)) lowerMap.set(k, col);
	}
	const ordered: string[] = [];
	for (const priority of LINK_FIELD_PRIORITY) {
		const actual = lowerMap.get(priority);
		if (actual) ordered.push(actual);
	}
	for (const col of rawCols) {
		const k = col.trim().toLowerCase();
		if (
			k &&
			!LINK_PRIORITY_SET.has(k) &&
			(k.includes('link') || k.includes('url') || k.includes('domain'))
		) {
			ordered.push(col);
		}
	}
	return ordered;
}

function isRowRejectedByStatus(statusRaw: string): boolean {
	const low = statusRaw.trim().toLowerCase();
	return low === 'ditolak' || low.startsWith('ditolak ') || low === 'rejected';
}

export function auditDatasetLinks(
	dataset: ParsedPreviewDataset,
	options?: {
		column?: string;
		respectRejectedStatus?: boolean;
	}
): DatasetLinkAudit {
	const detectedLinkColumns = detectDatasetLinkColumns(dataset);
	const selectedColumn =
		options?.column && options.column !== 'auto' ? options.column : 'auto';
	const respectRejectedStatus = Boolean(options?.respectRejectedStatus);

	const MAX_GROUPS = 250;
	const MAX_INVALID = 150;
	const MAX_MISMATCH = 150;

	const seen = new Map<string, { firstRow: number; firstLine: number; firstRaw: string; groupIdx?: number }>();
	const duplicateGroups: DatasetDuplicateGroup[] = [];
	const invalidSamples: DatasetInvalidLinkSample[] = [];
	const mismatchSamples: DatasetBentukCatatMismatch[] = [];

	let totalRows = 0;
	let checkedRows = 0;
	let emptyRows = 0;
	let duplicateRowCount = 0;
	let duplicateGroupCount = 0;
	let invalidRuleCount = 0;
	let missingSchemeCount = 0;
	let mismatchBentukCatatCount = 0;
	let rejectedStatusSkippedCount = 0;

	const inspectRow = (
		rowNum: number,
		lineNum: number,
		rawLink: string,
		sourceField: string,
		bentukCatatCell: string,
		statusCell: string
	) => {
		const trimmed = rawLink.trim();
		if (!trimmed) {
			emptyRows++;
			return;
		}
		checkedRows++;

		const validation = validateCompetitionLink(trimmed);
		if (!validation.structurallyValid) {
			invalidRuleCount++;
			if (invalidSamples.length < MAX_INVALID) {
				invalidSamples.push({
					row: rowNum,
					line: lineNum,
					raw: trimmed,
					canonical: validation.canonical,
					reasons: validation.reasons
				});
			}
		}
		if (!validation.hasHttpScheme) {
			missingSchemeCount++;
		}

		const actualBc = bentukCatatCell.trim();
		if (actualBc && validation.canonical && actualBc !== validation.canonical) {
			mismatchBentukCatatCount++;
			if (mismatchSamples.length < MAX_MISMATCH) {
				mismatchSamples.push({
					row: rowNum,
					line: lineNum,
					link: trimmed,
					expectedCanonical: validation.canonical,
					actualBentukCatat: actualBc
				});
			}
		}

		if (respectRejectedStatus && statusCell && isRowRejectedByStatus(statusCell)) {
			rejectedStatusSkippedCount++;
			return;
		}

		if (!validation.canonical) return;

		const prev = seen.get(validation.canonical);
		if (!prev) {
			seen.set(validation.canonical, {
				firstRow: rowNum,
				firstLine: lineNum,
				firstRaw: trimmed
			});
			return;
		}

		duplicateRowCount++;
		if (prev.groupIdx === undefined) {
			duplicateGroupCount++;
			if (duplicateGroups.length < MAX_GROUPS) {
				prev.groupIdx = duplicateGroups.length;
				duplicateGroups.push({
					canonical: validation.canonical,
					totalCount: 2,
					firstRow: prev.firstRow,
					firstLine: prev.firstLine,
					firstRaw: prev.firstRaw,
					duplicateRows: [
						{
							row: rowNum,
							line: lineNum,
							raw: trimmed,
							sourceField
						}
					],
					truncatedDuplicatesCount: 0
				});
			}
		} else {
			const grp = duplicateGroups[prev.groupIdx];
			grp.totalCount++;
			if (grp.duplicateRows.length < 15) {
				grp.duplicateRows.push({
					row: rowNum,
					line: lineNum,
					raw: trimmed,
					sourceField
				});
			} else {
				grp.truncatedDuplicatesCount++;
			}
		}
	};

	if (!dataset.empty && !dataset.parseError && !dataset.unsupportedMarkup) {
		if (dataset.formatKind === 'csv') {
			const headers = dataset.csvHeaders ?? [];
			const rows = dataset.csvRows ?? [];
			totalRows = rows.length;

			const lowerCols = headers.map((h) => h.trim().toLowerCase());
			const bcIdx = lowerCols.indexOf('bentuk_catat');
			const statusIdx = STATUS_FIELD_NAMES.map((s) => lowerCols.indexOf(s)).find((i) => i !== -1) ?? -1;

			const candidateCols: { name: string; idx: number }[] = [];
			if (selectedColumn !== 'auto') {
				const idx = headers.findIndex((h) => h === selectedColumn);
				if (idx !== -1) candidateCols.push({ name: selectedColumn, idx });
			} else {
				for (const name of detectedLinkColumns) {
					const idx = headers.indexOf(name);
					if (idx !== -1) candidateCols.push({ name, idx });
				}
			}

			for (let r = 0; r < rows.length; r++) {
				const row = rows[r];
				let pickedRaw = '';
				let pickedCol = '';
				for (const col of candidateCols) {
					const val = row[col.idx] ?? '';
					if (val.trim()) {
						pickedRaw = val;
						pickedCol = col.name;
						break;
					}
				}
				const bcCell = bcIdx !== -1 ? row[bcIdx] ?? '' : '';
				const stCell = statusIdx !== -1 ? row[statusIdx] ?? '' : '';
				inspectRow(r + 1, r + 2, pickedRaw, pickedCol, bcCell, stCell);
			}
		} else if (Array.isArray(dataset.jsonParsed)) {
			const items = dataset.jsonParsed;
			totalRows = items.length;
			for (let r = 0; r < items.length; r++) {
				const item = items[r];
				if (!item || typeof item !== 'object' || Array.isArray(item)) {
					emptyRows++;
					continue;
				}
				const rec = item as Record<string, unknown>;
				let pickedRaw = '';
				let pickedCol = '';
				if (selectedColumn !== 'auto') {
					const v = rec[selectedColumn];
					if (typeof v === 'string' && v.trim()) {
						pickedRaw = v;
						pickedCol = selectedColumn;
					}
				} else {
					for (const name of detectedLinkColumns) {
						const v = rec[name];
						if (typeof v === 'string' && v.trim()) {
							pickedRaw = v;
							pickedCol = name;
							break;
						}
					}
				}
				const bcRaw = typeof rec['bentuk_catat'] === 'string' ? rec['bentuk_catat'] : '';
				let stRaw = '';
				for (const sf of STATUS_FIELD_NAMES) {
					if (typeof rec[sf] === 'string' && (rec[sf] as string).trim()) {
						stRaw = rec[sf] as string;
						break;
					}
				}
				inspectRow(r + 1, r + 1, pickedRaw, pickedCol, bcRaw, stRaw);
			}
		}
	}

	duplicateGroups.sort((a, b) => b.totalCount - a.totalCount || a.firstRow - b.firstRow);

	return {
		detectedLinkColumns,
		selectedColumn,
		totalRows,
		checkedRows,
		emptyRows,
		uniqueCanonicalCount: seen.size,
		duplicateRowCount,
		duplicateGroupCount,
		invalidRuleCount,
		missingSchemeCount,
		mismatchBentukCatatCount,
		rejectedStatusSkippedCount,
		respectRejectedStatus,
		duplicateGroups,
		invalidSamples,
		mismatchSamples
	};
}

export interface CanonicalClaimMatch {
	found: boolean;
	canonical: string;
	firstRow?: number;
	firstLine?: number;
	firstRaw?: string;
	sourceField?: string;
}

export function findCanonicalClaimInDataset(
	dataset: ParsedPreviewDataset,
	rawOrCanonical: string,
	options?: { column?: string; respectRejectedStatus?: boolean }
): CanonicalClaimMatch {
	const canonical = canonicalizeCompetitionLink(rawOrCanonical);
	if (!canonical || dataset.empty || dataset.parseError || dataset.unsupportedMarkup) {
		return { found: false, canonical };
	}

	const detectedLinkColumns = detectDatasetLinkColumns(dataset);
	const selectedColumn =
		options?.column && options.column !== 'auto' ? options.column : 'auto';
	const respectRejectedStatus = Boolean(options?.respectRejectedStatus);

	if (dataset.formatKind === 'csv') {
		const headers = dataset.csvHeaders ?? [];
		const rows = dataset.csvRows ?? [];
		const lowerCols = headers.map((h) => h.trim().toLowerCase());
		const statusIdx = STATUS_FIELD_NAMES.map((s) => lowerCols.indexOf(s)).find((i) => i !== -1) ?? -1;
		const cols =
			selectedColumn !== 'auto'
				? headers.includes(selectedColumn)
					? [{ name: selectedColumn, idx: headers.indexOf(selectedColumn) }]
					: []
				: detectedLinkColumns
						.map((name) => ({ name, idx: headers.indexOf(name) }))
						.filter((c) => c.idx !== -1);

		for (let r = 0; r < rows.length; r++) {
			const row = rows[r];
			if (respectRejectedStatus && statusIdx !== -1 && isRowRejectedByStatus(row[statusIdx] ?? '')) {
				continue;
			}
			for (const col of cols) {
				const raw = (row[col.idx] ?? '').trim();
				if (!raw) continue;
				if (canonicalizeCompetitionLink(raw) === canonical) {
					return {
						found: true,
						canonical,
						firstRow: r + 1,
						firstLine: r + 2,
						firstRaw: raw,
						sourceField: col.name
					};
				}
				break;
			}
		}
		return { found: false, canonical };
	}

	if (Array.isArray(dataset.jsonParsed)) {
		const items = dataset.jsonParsed;
		const cols = selectedColumn !== 'auto' ? [selectedColumn] : detectedLinkColumns;
		for (let r = 0; r < items.length; r++) {
			const item = items[r];
			if (!item || typeof item !== 'object' || Array.isArray(item)) continue;
			const rec = item as Record<string, unknown>;
			if (respectRejectedStatus) {
				let rej = false;
				for (const sf of STATUS_FIELD_NAMES) {
					if (typeof rec[sf] === 'string' && isRowRejectedByStatus(rec[sf] as string)) {
						rej = true;
						break;
					}
				}
				if (rej) continue;
			}
			for (const col of cols) {
				const v = rec[col];
				if (typeof v !== 'string') continue;
				const raw = v.trim();
				if (!raw) continue;
				if (canonicalizeCompetitionLink(raw) === canonical) {
					return {
						found: true,
						canonical,
						firstRow: r + 1,
						firstLine: r + 1,
						firstRaw: raw,
						sourceField: col
					};
				}
				break;
			}
		}
	}

	return { found: false, canonical };
}

function serializeCsvMatrix(rows: string[][]): string {
	return rows
		.map((row) =>
			row
				.map((cell) => (/[",\n\r;]/.test(cell) ? `"${cell.replaceAll('"', '""')}"` : cell))
				.join(',')
		)
		.join('\n');
}

export function deduplicateContentByLink(
	content: string,
	kind: FormatKind,
	options?: { column?: string; respectRejectedStatus?: boolean }
): { ok: boolean; content: string; removedCount: number; keptCount: number; note: string } {
	const clean = stripUtf8Bom(content);
	if (!hasNonWhitespace(clean)) {
		return { ok: false, content, removedCount: 0, keptCount: 0, note: 'Buffer empty' };
	}

	const respectRejected = Boolean(options?.respectRejectedStatus);
	const seen = new Set<string>();
	let removedCount = 0;

	if (kind === 'csv') {
		const rows = parseCsvRows(clean);
		if (rows.length <= 1) {
			return { ok: false, content, removedCount: 0, keptCount: rows.length, note: 'No CSV rows to deduplicate' };
		}
		const headers = rows[0];
		const cols = options?.column && options.column !== 'auto'
			? [options.column]
			: detectDatasetLinkColumns({
					empty: false,
					unsupportedMarkup: false,
					formatKind: 'csv',
					loadedRows: rows.length - 1,
					loadedCols: headers.length,
					recoveredFromTruncated: false,
					rawSnippet: '',
					csvHeaders: headers
				});
		const colIndices = cols.map((c) => headers.indexOf(c)).filter((i) => i !== -1);
		const lowerCols = headers.map((h) => h.trim().toLowerCase());
		const statusIdx = STATUS_FIELD_NAMES.map((s) => lowerCols.indexOf(s)).find((i) => i !== -1) ?? -1;

		const keptRows: string[][] = [headers];
		for (let r = 1; r < rows.length; r++) {
			const row = rows[r];
			if (respectRejected && statusIdx !== -1 && isRowRejectedByStatus(row[statusIdx] ?? '')) {
				keptRows.push(row);
				continue;
			}
			let raw = '';
			for (const idx of colIndices) {
				if ((row[idx] ?? '').trim()) {
					raw = row[idx];
					break;
				}
			}
			const canon = canonicalizeCompetitionLink(raw);
			if (canon && seen.has(canon)) {
				removedCount++;
				continue;
			}
			if (canon) seen.add(canon);
			keptRows.push(row);
		}

		if (removedCount === 0) {
			return {
				ok: true,
				content,
				removedCount: 0,
				keptCount: rows.length - 1,
				note: 'No duplicate canonical links found to remove'
			};
		}
		return {
			ok: true,
			content: serializeCsvMatrix(keptRows),
			removedCount,
			keptCount: keptRows.length - 1,
			note: `Removed ${removedCount} duplicate link row(s) (${keptRows.length - 1} unique kept)`
		};
	}

	try {
		const parsed = JSON.parse(clean) as unknown;
		if (!Array.isArray(parsed)) {
			return { ok: false, content, removedCount: 0, keptCount: 1, note: 'JSON root must be an array to deduplicate links' };
		}
		const colInfo = collectJsonArrayColumns(
			parsed.filter((x): x is Record<string, unknown> => Boolean(x && typeof x === 'object' && !Array.isArray(x)))
		);
		const cols =
			options?.column && options.column !== 'auto'
				? [options.column]
				: detectDatasetLinkColumns({
						empty: false,
						unsupportedMarkup: false,
						formatKind: 'json',
						loadedRows: parsed.length,
						loadedCols: colInfo.totalCols,
						recoveredFromTruncated: false,
						rawSnippet: '',
						jsonCols: colInfo.cols
					});

		const kept: unknown[] = [];
		for (const item of parsed) {
			if (!item || typeof item !== 'object' || Array.isArray(item)) {
				kept.push(item);
				continue;
			}
			const rec = item as Record<string, unknown>;
			if (respectRejected) {
				let isRej = false;
				for (const sf of STATUS_FIELD_NAMES) {
					if (typeof rec[sf] === 'string' && isRowRejectedByStatus(rec[sf] as string)) {
						isRej = true;
						break;
					}
				}
				if (isRej) {
					kept.push(item);
					continue;
				}
			}
			let raw = '';
			for (const c of cols) {
				if (typeof rec[c] === 'string' && (rec[c] as string).trim()) {
					raw = rec[c] as string;
					break;
				}
			}
			const canon = canonicalizeCompetitionLink(raw);
			if (canon && seen.has(canon)) {
				removedCount++;
				continue;
			}
			if (canon) seen.add(canon);
			kept.push(item);
		}

		if (removedCount === 0) {
			return {
				ok: true,
				content,
				removedCount: 0,
				keptCount: parsed.length,
				note: 'No duplicate canonical links found to remove'
			};
		}
		return {
			ok: true,
			content: JSON.stringify(kept, null, 2),
			removedCount,
			keptCount: kept.length,
			note: `Removed ${removedCount} duplicate link record(s) (${kept.length} unique kept)`
		};
	} catch (err) {
		const msg = err instanceof Error ? err.message : 'Invalid JSON';
		return { ok: false, content, removedCount: 0, keptCount: 0, note: `JSON syntax error: ${msg}` };
	}
}
