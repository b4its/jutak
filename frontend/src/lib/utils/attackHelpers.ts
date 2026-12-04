export type AttackSessionMode = 'editor' | 'uploader';

export type EditorMode = 'source' | 'split' | 'rich';

export type FormatKind =
	| 'html-doc'
	| 'html-frag'
	| 'svg-xml'
	| 'json'
	| 'csv'
	| 'markdown'
	| 'yaml'
	| 'css'
	| 'code'
	| 'sql'
	| 'text';

export type FormatSelector = 'auto' | FormatKind;

export interface FormatInfo {
	kind: FormatKind;
	label: string;
	ext: string;
	mime: string;
}

export type FilePreviewKind =
	| 'markup'
	| 'data-text'
	| 'image'
	| 'pdf'
	| 'audio'
	| 'video'
	| 'font'
	| 'binary';

export interface AttachedFileAnalysis extends HtmlAnalysis {
	formatLabel: string;
	formatKind: FormatKind;
	isBinaryLikely: boolean;
	lineCount: number;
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
	hexPreview: string;
	objectUrl?: string;
	analysis: AttachedFileAnalysis;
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
	file_type: string;
	bytes: number;
	sha256: string;
}

export interface RustUploadBatchResponse {
	ok: boolean;
	session: string;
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
	errors: string[];
}

export interface UploaderAggregateAnalysis {
	fileCount: number;
	totalBytes: number;
	textFileCount: number;
	binaryFileCount: number;
	htmlFileCount: number;
	tagCount: number;
	scriptCount: number;
	styleCount: number;
	formCount: number;
	iframeCount: number;
	uniqueTags: string[];
	extensions: string[];
}

export interface SessionSubmissionReceipt {
	id: string;
	session: AttackSessionMode;
	target: string;
	summary: string;
	digest: string;
	submittedAt: string;
}

export interface HtmlAnalysis {
	isFullDoc: boolean;
	tagCount: number;
	scriptCount: number;
	styleCount: number;
	formCount: number;
	iframeCount: number;
	uniqueTags: string[];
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

export const FORMAT_META: Record<FormatKind, { label: string; ext: string; mime: string }> = {
	'html-doc': { label: 'HTML5 DOC', ext: 'html', mime: 'text/html;charset=utf-8' },
	'html-frag': { label: 'HTML FRAGMENT', ext: 'html', mime: 'text/html;charset=utf-8' },
	'svg-xml': { label: 'XML / SVG', ext: 'xml', mime: 'application/xml;charset=utf-8' },
	json: { label: 'JSON', ext: 'json', mime: 'application/json;charset=utf-8' },
	csv: { label: 'CSV TABLE', ext: 'csv', mime: 'text/csv;charset=utf-8' },
	markdown: { label: 'MARKDOWN', ext: 'md', mime: 'text/markdown;charset=utf-8' },
	yaml: { label: 'YAML', ext: 'yml', mime: 'text/yaml;charset=utf-8' },
	css: { label: 'CSS', ext: 'css', mime: 'text/css;charset=utf-8' },
	code: { label: 'JS / CODE', ext: 'js', mime: 'text/javascript;charset=utf-8' },
	sql: { label: 'SQL', ext: 'sql', mime: 'application/sql;charset=utf-8' },
	text: { label: 'PLAIN TEXT', ext: 'txt', mime: 'text/plain;charset=utf-8' }
};

export const FORMAT_OPTIONS: { value: FormatSelector; label: string }[] = [
	{ value: 'auto', label: 'AUTO DETECT' },
	{ value: 'html-doc', label: 'HTML5 DOC' },
	{ value: 'html-frag', label: 'HTML FRAGMENT' },
	{ value: 'json', label: 'JSON' },
	{ value: 'csv', label: 'CSV' },
	{ value: 'markdown', label: 'MARKDOWN (.md)' },
	{ value: 'svg-xml', label: 'XML / SVG' },
	{ value: 'yaml', label: 'YAML' },
	{ value: 'css', label: 'CSS' },
	{ value: 'code', label: 'JS / CODE' },
	{ value: 'sql', label: 'SQL' },
	{ value: 'text', label: 'PLAIN TEXT' }
];

const HTML_SNIPPETS: SnippetButton[] = [
	{ label: '<div>', title: 'Wrap or insert <div>', openTag: '<div>', closeTag: '</div>', placeholder: 'content' },
	{ label: '<section>', title: 'Insert <section>', openTag: '<section>\n  ', closeTag: '\n</section>', placeholder: '<h2>Title</h2>' },
	{ label: '<a>', title: 'Insert <a> hyperlink', openTag: '<a href="https://">', closeTag: '</a>', placeholder: 'link' },
	{ label: '<style>', title: 'Insert <style> CSS block', openTag: '<style>\n  ', closeTag: '\n</style>', placeholder: 'body { color: #e0f2fe; }' },
	{ label: '<script>', title: 'Insert <script> JS block', openTag: '<script>\n  ', closeTag: '\n</script>', placeholder: "console.log('ready');" },
	{ label: '<form>', title: 'Insert <form> block', openTag: '<form action="" method="POST">\n  ', closeTag: '\n</form>', placeholder: '<input type="text" name="payload" />' },
	{ label: '<!-- -->', title: 'Insert HTML comment', openTag: '<!-- ', closeTag: ' -->', placeholder: 'comment' }
];

const JSON_SNIPPETS: SnippetButton[] = [
	{ label: '{}', title: 'Wrap or insert JSON object', openTag: '{\n  ', closeTag: '\n}', placeholder: '"key": "value"' },
	{ label: '[]', title: 'Wrap or insert JSON array', openTag: '[\n  ', closeTag: '\n]', placeholder: '"item"' },
	{ label: '"k":"v"', title: 'Insert key-value property', openTag: '"', closeTag: '": ""', placeholder: 'property' },
	{ label: 'true', title: 'Insert boolean true', openTag: 'true', closeTag: '', placeholder: '' },
	{ label: 'null', title: 'Insert null value', openTag: 'null', closeTag: '', placeholder: '' }
];

const CSV_SNIPPETS: SnippetButton[] = [
	{ label: 'Header Row', title: 'Insert CSV header row', openTag: 'id,name,format,status\n', closeTag: '', placeholder: '' },
	{ label: '"Quoted"', title: 'Wrap cell in CSV quotes', openTag: '"', closeTag: '"', placeholder: 'cell, value' },
	{ label: ',col', title: 'Insert comma column separator', openTag: ',', closeTag: '', placeholder: 'value' },
	{ label: '+ Row', title: 'Insert sample CSV data row', openTag: '\n1,sample,csv,active', closeTag: '', placeholder: '' }
];

const MARKDOWN_SNIPPETS: SnippetButton[] = [
	{ label: '# H1', title: 'Insert Markdown H1 heading', openTag: '# ', closeTag: '', placeholder: 'Heading' },
	{ label: '## H2', title: 'Insert Markdown H2 heading', openTag: '## ', closeTag: '', placeholder: 'Subheading' },
	{ label: '**B**', title: 'Bold text', openTag: '**', closeTag: '**', placeholder: 'bold' },
	{ label: '*I*', title: 'Italic text', openTag: '*', closeTag: '*', placeholder: 'italic' },
	{ label: '`code`', title: 'Inline code', openTag: '`', closeTag: '`', placeholder: 'code' },
	{ label: '```', title: 'Code block fence', openTag: '```\n', closeTag: '\n```', placeholder: '// code' },
	{ label: '[]()', title: 'Markdown link', openTag: '[', closeTag: '](https://example.com)', placeholder: 'link text' },
	{ label: '| Table |', title: 'Markdown table', openTag: '| Column A | Column B |\n| --- | --- |\n| ', closeTag: ' | Value |', placeholder: 'Item' }
];

const GENERAL_SNIPPETS: SnippetButton[] = [
	{ label: '# Comment', title: 'Insert # comment line', openTag: '# ', closeTag: '', placeholder: 'comment' },
	{ label: '/* */', title: 'Insert block comment', openTag: '/* ', closeTag: ' */', placeholder: 'note' },
	{ label: 'key: val', title: 'Insert key-value line', openTag: '', closeTag: ': value', placeholder: 'key' },
	{ label: 'SELECT', title: 'Insert SQL SELECT clause', openTag: 'SELECT * FROM ', closeTag: ' WHERE 1 = 1;', placeholder: 'targets' }
];

export function getSnippetsForFormat(kind: FormatKind): SnippetButton[] {
	switch (kind) {
		case 'json':
			return JSON_SNIPPETS;
		case 'csv':
			return CSV_SNIPPETS;
		case 'markdown':
			return MARKDOWN_SNIPPETS;
		case 'yaml':
		case 'css':
		case 'code':
		case 'sql':
			return GENERAL_SNIPPETS;
		default:
			return HTML_SNIPPETS;
	}
}

const TEXT_EXTENSIONS = new Set([
	'html',
	'htm',
	'xhtml',
	'shtml',
	'mhtml',
	'mht',
	'vue',
	'svelte',
	'astro',
	'ejs',
	'hbs',
	'jsp',
	'asp',
	'aspx',
	'txt',
	'md',
	'markdown',
	'json',
	'jsonl',
	'ndjson',
	'xml',
	'rss',
	'atom',
	'xsl',
	'xsd',
	'svg',
	'csv',
	'tsv',
	'js',
	'mjs',
	'cjs',
	'ts',
	'mts',
	'jsx',
	'tsx',
	'css',
	'scss',
	'less',
	'sql',
	'yaml',
	'yml',
	'toml',
	'ini',
	'conf',
	'env',
	'log',
	'sh',
	'bash',
	'py',
	'rs',
	'php',
	'rb',
	'go',
	'java',
	'c',
	'cpp',
	'h',
	'eml'
]);

const VOID_HTML_TAGS = new Set([
	'!doctype',
	'area',
	'base',
	'br',
	'col',
	'embed',
	'hr',
	'img',
	'input',
	'link',
	'meta',
	'param',
	'source',
	'track',
	'wbr'
]);

const RAW_BLOCK_TAGS = new Set(['script', 'style', 'pre', 'textarea']);

const COMMON_HTML_TAG_NAMES = new Set([
	'a', 'abbr', 'address', 'article', 'aside', 'audio', 'b', 'base', 'blockquote',
	'body', 'br', 'button', 'canvas', 'caption', 'code', 'col', 'colgroup', 'data',
	'dd', 'del', 'details', 'dfn', 'dialog', 'div', 'dl', 'dt', 'em', 'embed',
	'fieldset', 'figcaption', 'figure', 'footer', 'form', 'h1', 'h2', 'h3', 'h4',
	'h5', 'h6', 'head', 'header', 'hr', 'html', 'i', 'iframe', 'img', 'input',
	'ins', 'kbd', 'label', 'legend', 'li', 'link', 'main', 'map', 'mark', 'menu',
	'meta', 'meter', 'nav', 'noscript', 'object', 'ol', 'optgroup', 'option',
	'output', 'p', 'picture', 'pre', 'progress', 'q', 's', 'samp', 'script',
	'section', 'select', 'small', 'source', 'span', 'strong', 'style', 'sub',
	'summary', 'sup', 'table', 'tbody', 'td', 'template', 'textarea', 'tfoot',
	'th', 'thead', 'time', 'title', 'tr', 'track', 'u', 'ul', 'var', 'video', 'wbr'
]);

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
	if (dotIdx <= 0 || dotIdx === clean.length - 1) return 'BIN';
	return clean.slice(dotIdx + 1).toUpperCase().slice(0, 8);
}

export function isLikelyTextExtension(filename: string, mimeType = ''): boolean {
	if (mimeType.startsWith('text/')) return true;
	if (
		mimeType.includes('json') ||
		mimeType.includes('xml') ||
		mimeType.includes('javascript') ||
		mimeType.includes('ecmascript') ||
		mimeType.includes('html') ||
		mimeType.includes('svg') ||
		mimeType.includes('yaml') ||
		mimeType.includes('csv')
	) {
		return true;
	}
	const ext = getFileExtension(filename).toLowerCase();
	return TEXT_EXTENSIONS.has(ext);
}

export async function readFileAsTextSmart(
	file: File
): Promise<{ text: string; isBinaryLikely: boolean }> {
	const buffer = await file.arrayBuffer();
	const bytes = new Uint8Array(buffer);
	const sampleLen = Math.min(bytes.length, 4096);
	let suspiciousBytes = 0;

	for (let i = 0; i < sampleLen; i++) {
		const b = bytes[i];
		if (b === 0) {
			suspiciousBytes += 10;
			break;
		}
		if (b < 32 && b !== 9 && b !== 10 && b !== 13) {
			suspiciousBytes++;
		}
	}

	const isBinaryLikely =
		sampleLen > 0 &&
		(suspiciousBytes >= 10 || suspiciousBytes / sampleLen > 0.15) &&
		!isLikelyTextExtension(file.name, file.type);

	const decoder = new TextDecoder('utf-8', { fatal: false });
	return {
		text: decoder.decode(bytes),
		isBinaryLikely
	};
}

const IMAGE_EXTENSIONS = new Set([
	'png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'ico', 'avif', 'tiff', 'tif'
]);

const AUDIO_EXTENSIONS = new Set(['mp3', 'wav', 'ogg', 'flac', 'aac', 'm4a', 'opus']);
const VIDEO_EXTENSIONS = new Set(['mp4', 'webm', 'mov', 'mkv', 'ogv', 'm4v']);
const FONT_EXTENSIONS = new Set(['woff', 'woff2', 'ttf', 'otf']);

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

export function classifyFilePreviewKind(
	file: File,
	formatKind: FormatKind,
	isBinaryLikely: boolean
): FilePreviewKind {
	const mime = (file.type || '').toLowerCase();
	const ext = getFileExtension(file.name).toLowerCase();

	if (ext === 'svg' || mime === 'image/svg+xml') {
		return 'markup';
	}
	if (mime.startsWith('image/') || IMAGE_EXTENSIONS.has(ext)) {
		return 'image';
	}
	if (mime === 'application/pdf' || ext === 'pdf') {
		return 'pdf';
	}
	if (mime.startsWith('audio/') || AUDIO_EXTENSIONS.has(ext)) {
		return 'audio';
	}
	if (mime.startsWith('video/') || VIDEO_EXTENSIONS.has(ext)) {
		return 'video';
	}
	if (mime.startsWith('font/') || FONT_EXTENSIONS.has(ext)) {
		return 'font';
	}
	if (!isBinaryLikely) {
		if (formatKind === 'html-doc' || formatKind === 'html-frag' || formatKind === 'svg-xml') {
			return 'markup';
		}
		return 'data-text';
	}
	return 'binary';
}

export async function inspectAndPrepareFile(file: File): Promise<{
	sha256: string;
	previewKind: FilePreviewKind;
	previewText: string;
	hexPreview: string;
	objectUrl?: string;
	analysis: AttachedFileAnalysis;
}> {
	const maxFullHashBytes = 25 * 1024 * 1024;
	const maxTextPreviewBytes = 512 * 1024;
	const mime = (file.type || '').toLowerCase();
	const ext = getFileExtension(file.name).toLowerCase();

	const isSvg = ext === 'svg' || mime === 'image/svg+xml';
	const isMediaOrPdf =
		!isSvg &&
		(mime.startsWith('image/') ||
			mime.startsWith('audio/') ||
			mime.startsWith('video/') ||
			mime.startsWith('font/') ||
			mime === 'application/pdf' ||
			IMAGE_EXTENSIONS.has(ext) ||
			AUDIO_EXTENSIONS.has(ext) ||
			VIDEO_EXTENSIONS.has(ext) ||
			FONT_EXTENSIONS.has(ext) ||
			ext === 'pdf');

	const objectUrl =
		isMediaOrPdf && typeof URL !== 'undefined' && typeof URL.createObjectURL === 'function'
			? URL.createObjectURL(file)
			: undefined;

	let sha256 = '';
	let sampleBytes: Uint8Array;
	let fullBuffer: ArrayBuffer | null = null;

	try {
		if (file.size <= maxFullHashBytes) {
			fullBuffer = await file.arrayBuffer();
			sha256 = await computeSha256(fullBuffer);
			sampleBytes = new Uint8Array(fullBuffer);
		} else {
			// Sample first 512 KB for preview/inspection on huge files without exhausting RAM
			const headSlice = await file.slice(0, maxTextPreviewBytes).arrayBuffer();
			sampleBytes = new Uint8Array(headSlice);
			sha256 = `head:${(await computeSha256(headSlice)).slice(0, 16)}`;
		}
	} catch {
		return {
			sha256: '',
			previewKind: isMediaOrPdf ? classifyFilePreviewKind(file, 'text', true) : 'binary',
			previewText: '',
			hexPreview: '',
			objectUrl,
			analysis: {
				isFullDoc: false,
				tagCount: 0,
				scriptCount: 0,
				styleCount: 0,
				formCount: 0,
				iframeCount: 0,
				uniqueTags: [],
				formatLabel: 'UNREADABLE',
				formatKind: 'text',
				isBinaryLikely: true,
				lineCount: 0,
				inspected: false
			}
		};
	}

	// Binary check on first 4 KB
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
		(checkLen > 0 &&
			(suspiciousBytes >= 10 || suspiciousBytes / checkLen > 0.15) &&
			!isLikelyTextExtension(file.name, file.type)) ||
		(isMediaOrPdf && ext !== 'svg' && mime !== 'image/svg+xml');

	const hexPreview = formatHexDump(sampleBytes, 512);

	if (isBinaryLikely) {
		const kind = classifyFilePreviewKind(file, 'text', true);
		return {
			sha256,
			previewKind: kind,
			previewText: '',
			hexPreview,
			objectUrl,
			analysis: {
				isFullDoc: false,
				tagCount: 0,
				scriptCount: 0,
				styleCount: 0,
				formCount: 0,
				iframeCount: 0,
				uniqueTags: [],
				formatLabel: kind === 'image' ? 'IMAGE' : kind.toUpperCase(),
				formatKind: 'text',
				isBinaryLikely: true,
				lineCount: 0,
				inspected: true
			}
		};
	}

	const textBytes =
		sampleBytes.length > maxTextPreviewBytes
			? sampleBytes.slice(0, maxTextPreviewBytes)
			: sampleBytes;
	const decodedPreview = new TextDecoder('utf-8', { fatal: false }).decode(textBytes);
	const fullTextForAnalysis =
		sampleBytes.length <= maxTextPreviewBytes
			? decodedPreview
			: new TextDecoder('utf-8', { fatal: false }).decode(sampleBytes.slice(0, 1024 * 1024));

	const fmt = detectContentFormat(fullTextForAnalysis, ext);
	const html = analyzeHtmlDocument(fullTextForAnalysis);
	const previewKind = classifyFilePreviewKind(file, fmt.kind, false);

	return {
		sha256,
		previewKind,
		previewText: decodedPreview,
		hexPreview,
		objectUrl,
		analysis: {
			...html,
			formatLabel: fmt.label,
			formatKind: fmt.kind,
			isBinaryLikely: false,
			lineCount: fullTextForAnalysis === '' ? 0 : fullTextForAnalysis.split('\n').length,
			inspected: true
		}
	};
}

interface DropEntryLike {
	isFile: boolean;
	isDirectory: boolean;
	name: string;
	fullPath?: string;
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
			detail = 'Rust backend server is offline or unreachable on port 8080';
		} else {
			detail = statusText.trim() || 'Request failed';
		}
	}

	return `Batch #${batchIndex + 1} (HTTP ${status}): ${detail.slice(0, 140)}`;
}

export async function uploadFilesInParallel(
	items: AttachedFileItem[],
	session: string,
	options?: {
		concurrency?: number;
		signal?: AbortSignal;
		onProgress?: (progress: ParallelUploadProgress) => void;
	}
): Promise<ParallelUploadProgress> {
	const batches = createUploadBatches(items);
	const totalFiles = items.length;
	const totalBytes = items.reduce((acc, f) => acc + f.size, 0);
	const concurrency = Math.max(1, Math.min(options?.concurrency ?? 6, batches.length || 1));
	const startedAt = performance.now();

	let cursor = 0;
	let uploadedFiles = 0;
	let failedFiles = 0;
	let uploadedBytes = 0;
	let completedBatches = 0;
	let targetDir = '';
	let stoppedUnreachable = false;
	const typeSet = new Set<string>();
	const errors: string[] = [];

	function emitProgress() {
		const elapsedSecs = Math.max((performance.now() - startedAt) / 1000, 0.001);
		const throughputMbS = Math.round(((uploadedBytes / (1024 * 1024)) / elapsedSecs) * 100) / 100;
		options?.onProgress?.({
			uploadedFiles,
			failedFiles,
			uploadedBytes,
			totalFiles,
			totalBytes,
			completedBatches,
			totalBatches: batches.length,
			throughputMbS,
			targetDir,
			typeDirs: Array.from(typeSet).sort(),
			errors: [...errors]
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
			formData.append('session', session);

			for (const item of batch) {
				const sendName = item.relativePath || item.name;
				formData.append('files', item.file, sendName);
			}

			const query = new URLSearchParams({ session });
			let res: Response;
			try {
				res = await fetch(`/api/upload?${query.toString()}`, {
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
			uploadedFiles += payload.uploaded_count;
			failedFiles += payload.failed_count;
			uploadedBytes += payload.total_bytes;
			for (const td of payload.type_dirs ?? []) {
				if (td) typeSet.add(td);
			}
			for (const fmeta of payload.files ?? []) {
				if (fmeta.file_type) typeSet.add(fmeta.file_type);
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

	await Promise.all(Array.from({ length: concurrency }, () => runWorker()));

	if (stoppedUnreachable) {
		failedFiles = Math.max(failedFiles, totalFiles - uploadedFiles);
	}

	const elapsedSecs = Math.max((performance.now() - startedAt) / 1000, 0.001);
	return {
		uploadedFiles,
		failedFiles,
		uploadedBytes,
		totalFiles,
		totalBytes,
		completedBatches,
		totalBatches: batches.length,
		throughputMbS: Math.round(((uploadedBytes / (1024 * 1024)) / elapsedSecs) * 100) / 100,
		targetDir,
		typeDirs: Array.from(typeSet).sort(),
		errors
	};
}

export function resolveEditorUploadFilename(
	targetLabel: string,
	content: string,
	selector: FormatSelector
): { filename: string; format: FormatInfo } {
	const format = detectContentFormat(content, selector);
	const isSvg = format.kind === 'svg-xml' && /^\s*(?:<\?xml[\s\S]*?\?>\s*)?<svg[\s>]/i.test(content);
	const ext = isSvg ? 'svg' : format.ext;
	const rawBase = targetLabel.trim().replace(/[^a-zA-Z0-9._-]+/g, '_') || 'editor-payload';
	const suffix = `.${ext}`;
	const filename = rawBase.toLowerCase().endsWith(suffix)
		? rawBase
		: `${rawBase.replace(/\.+$/, '')}${suffix}`;
	return { filename, format };
}

export async function uploadTextEditorPayload(
	content: string,
	targetLabel: string,
	selector: FormatSelector,
	signal?: AbortSignal
): Promise<{
	filename: string;
	format: FormatInfo;
	response: RustUploadBatchResponse;
}> {
	const { filename, format } = resolveEditorUploadFilename(targetLabel, content, selector);
	const session = targetLabel.trim() || 'session-alpha-01';
	const file = new File([content], filename, { type: format.mime });
	const formData = new FormData();
	formData.append('session', session);
	formData.append('files', file, filename);

	const query = new URLSearchParams({ session });
	const res = await fetch(`/api/upload?${query.toString()}`, {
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

	return { filename, format, response };
}

export async function inspectUploadedFile(file: File): Promise<AttachedFileAnalysis> {
	const result = await inspectAndPrepareFile(file);
	if (result.objectUrl && typeof URL !== 'undefined') {
		URL.revokeObjectURL(result.objectUrl);
	}
	return result.analysis;
}

export function aggregateUploaderAnalysis(files: AttachedFileItem[]): UploaderAggregateAnalysis {
	const tagSet = new Set<string>();
	const extSet = new Set<string>();
	let totalBytes = 0;
	let textFileCount = 0;
	let binaryFileCount = 0;
	let htmlFileCount = 0;
	let tagCount = 0;
	let scriptCount = 0;
	let styleCount = 0;
	let formCount = 0;
	let iframeCount = 0;

	for (const item of files) {
		totalBytes += item.size;
		extSet.add(item.extension);

		if (item.analysis.isBinaryLikely) {
			binaryFileCount++;
		} else {
			textFileCount++;
		}

		if (item.analysis.tagCount > 0) {
			htmlFileCount++;
		}

		tagCount += item.analysis.tagCount;
		scriptCount += item.analysis.scriptCount;
		styleCount += item.analysis.styleCount;
		formCount += item.analysis.formCount;
		iframeCount += item.analysis.iframeCount;

		for (const tag of item.analysis.uniqueTags) {
			tagSet.add(tag);
		}
	}

	return {
		fileCount: files.length,
		totalBytes,
		textFileCount,
		binaryFileCount,
		htmlFileCount,
		tagCount,
		scriptCount,
		styleCount,
		formCount,
		iframeCount,
		uniqueTags: Array.from(tagSet).slice(0, 12),
		extensions: Array.from(extSet)
	};
}

export async function computeSha256(data: string | ArrayBuffer): Promise<string> {
	if (typeof crypto === 'undefined' || !crypto.subtle) {
		return 'sha256-unavailable';
	}
	const buffer =
		typeof data === 'string' ? new TextEncoder().encode(data).buffer : data;
	const hashBuffer = await crypto.subtle.digest('SHA-256', buffer);
	return Array.from(new Uint8Array(hashBuffer))
		.map((b) => b.toString(16).padStart(2, '0'))
		.join('');
}

export function parseCsvRows(csvText: string): string[][] {
	const normalized = csvText.replace(/\r\n/g, '\n').replace(/\r/g, '\n').trim();
	if (!normalized) return [];

	const firstLine = normalized.split('\n')[0] ?? '';
	const tabCount = (firstLine.match(/\t/g) ?? []).length;
	const commaCount = (firstLine.match(/,/g) ?? []).length;
	const semiCount = (firstLine.match(/;/g) ?? []).length;
	const delimiter =
		tabCount > commaCount && tabCount >= 1
			? '\t'
			: semiCount > commaCount && commaCount === 0
				? ';'
				: ',';

	const rows: string[][] = [];
	let currentRow: string[] = [];
	let currentCell = '';
	let inQuotes = false;

	for (let i = 0; i < normalized.length; i++) {
		const ch = normalized[i];
		const next = normalized[i + 1];

		if (inQuotes) {
			if (ch === '"' && next === '"') {
				currentCell += '"';
				i++;
			} else if (ch === '"') {
				inQuotes = false;
			} else {
				currentCell += ch;
			}
			continue;
		}

		if (ch === '"') {
			inQuotes = true;
		} else if (ch === delimiter) {
			currentRow.push(currentCell.trim());
			currentCell = '';
		} else if (ch === '\n') {
			currentRow.push(currentCell.trim());
			rows.push(currentRow);
			currentRow = [];
			currentCell = '';
		} else {
			currentCell += ch;
		}
	}

	if (currentCell.length > 0 || currentRow.length > 0) {
		currentRow.push(currentCell.trim());
		rows.push(currentRow);
	}

	return rows.filter((row) => row.some((cell) => cell.length > 0));
}

function isLikelyCsv(content: string): boolean {
	const lines = content
		.trim()
		.split(/\r?\n/)
		.map((l) => l.trim())
		.filter(Boolean);
	if (lines.length < 2) return false;
	if (/[<{};]/.test(lines[0]) && !lines[0].includes(',')) return false;

	const rows = parseCsvRows(lines.slice(0, 6).join('\n'));
	if (rows.length < 2) return false;
	const colCount = rows[0].length;
	if (colCount < 2) return false;

	return rows.slice(1).every((r) => r.length === colCount);
}

function resolveFormatInfo(kind: FormatKind, content = ''): FormatInfo {
	const meta = FORMAT_META[kind];
	if (kind === 'svg-xml' && /^\s*<svg[\s>]/i.test(content)) {
		return { kind, label: 'SVG VECTOR', ext: 'svg', mime: 'image/svg+xml;charset=utf-8' };
	}
	return { kind, ...meta };
}

export function detectContentFormat(content: string, preferredHint?: string): FormatInfo {
	const trimmed = content.trim();

	if (preferredHint && preferredHint !== 'auto' && preferredHint in FORMAT_META) {
		return resolveFormatInfo(preferredHint as FormatKind, trimmed);
	}

	if (!trimmed) {
		return { kind: 'text', label: 'EMPTY BUFFER', ext: 'txt', mime: 'text/plain;charset=utf-8' };
	}

	if (/^<!doctype\s+html/i.test(trimmed) || /<html[\s>]/i.test(trimmed)) {
		return resolveFormatInfo('html-doc', trimmed);
	}

	// MHTML saved web archive
	if (/^MIME-Version:/im.test(trimmed) && /Content-Type:\s*text\/html/i.test(trimmed)) {
		return resolveFormatInfo('html-doc', trimmed);
	}

	if (/^<\?xml/i.test(trimmed) || /^<svg[\s>]/i.test(trimmed)) {
		return resolveFormatInfo('svg-xml', trimmed);
	}

	// PHP / ASP / JSP containing HTML website markup
	if (/^<\?(?:php|=)/i.test(trimmed) && /<[a-zA-Z][a-zA-Z0-9-]*[\s>]/.test(trimmed)) {
		return resolveFormatInfo('html-frag', trimmed);
	}

	// Vue / Svelte / Astro component templates
	if (
		preferredHint === 'vue' ||
		preferredHint === 'svelte' ||
		preferredHint === 'astro' ||
		/<template\b[^>]*>[\s\S]*<\/template>/i.test(trimmed)
	) {
		return resolveFormatInfo('html-frag', trimmed);
	}

	if (trimmed.startsWith('{') || trimmed.startsWith('[')) {
		try {
			JSON.parse(trimmed);
			return resolveFormatInfo('json', trimmed);
		} catch {
			// Fall through
		}
	}

	if (preferredHint === 'jsonl' || preferredHint === 'ndjson') {
		return resolveFormatInfo('json', trimmed);
	}

	const tagMatch = /<([a-zA-Z][a-zA-Z0-9:-]*)(?=[\s/>])[^>]*>/.exec(trimmed);
	if (tagMatch) {
		const firstTag = tagMatch[1].toLowerCase();
		if (
			preferredHint === 'xml' ||
			preferredHint === 'rss' ||
			preferredHint === 'atom' ||
			(!COMMON_HTML_TAG_NAMES.has(firstTag) && new RegExp(`</${firstTag}>`, 'i').test(trimmed))
		) {
			return resolveFormatInfo('svg-xml', trimmed);
		}
		return resolveFormatInfo('html-frag', trimmed);
	}

	if (preferredHint === 'yml' || preferredHint === 'yaml') {
		return resolveFormatInfo('yaml', trimmed);
	}
	if (preferredHint === 'css' || preferredHint === 'scss' || preferredHint === 'less') {
		return resolveFormatInfo('css', trimmed);
	}
	if (preferredHint === 'sql') {
		return resolveFormatInfo('sql', trimmed);
	}
	if (preferredHint === 'csv' || preferredHint === 'tsv') {
		return resolveFormatInfo('csv', trimmed);
	}

	if (
		preferredHint === 'md' ||
		preferredHint === 'markdown' ||
		/^(#{1,6}\s+\S|```|\*\s+\S|-\s+\S|\d+\.\s+\S|>\s+\S)/m.test(trimmed) ||
		/(\*\*[^*]+\*\*|\[[^\]]+\]\([^)]+\))/m.test(trimmed)
	) {
		return resolveFormatInfo('markdown', trimmed);
	}

	if (isLikelyCsv(trimmed)) {
		return resolveFormatInfo('csv', trimmed);
	}

	if (
		/^\s*(SELECT|INSERT|UPDATE|DELETE|CREATE|ALTER|DROP|WITH)\b/i.test(trimmed) &&
		/\b(FROM|INTO|TABLE|SET|WHERE|VALUES)\b/i.test(trimmed)
	) {
		return resolveFormatInfo('sql', trimmed);
	}

	if (/^[.#a-zA-Z*:[\]][^{]+\{[^}]*:[^}]*\}/m.test(trimmed) && !trimmed.startsWith('{')) {
		return resolveFormatInfo('css', trimmed);
	}

	if (
		/^(---\s*\n)?[a-zA-Z0-9_.-]+:\s*(\S.*)?$/m.test(trimmed) &&
		trimmed.split('\n').filter((l) => /^[a-zA-Z0-9_.-]+:\s*/.test(l.trim())).length >= 2 &&
		!/[{};]/.test(trimmed)
	) {
		return resolveFormatInfo('yaml', trimmed);
	}

	if (
		preferredHint === 'js' ||
		preferredHint === 'ts' ||
		/\b(const|let|var|function|import|export|async|return)\b/.test(trimmed)
	) {
		return resolveFormatInfo('code', trimmed);
	}

	return resolveFormatInfo('text', trimmed);
}

export function formatContentByKind(
	content: string,
	kind: FormatKind
): { formatted: string; note: string } {
	if (!content.trim()) {
		return { formatted: content, note: 'Buffer empty' };
	}

	if (kind === 'json') {
		try {
			const parsed = JSON.parse(content);
			return {
				formatted: JSON.stringify(parsed, null, 2),
				note: 'Formatted valid JSON (2-space indent)'
			};
		} catch (err) {
			const reason = err instanceof Error ? err.message : 'Invalid JSON';
			return { formatted: content, note: `JSON syntax error: ${reason}` };
		}
	}

	if (kind === 'html-doc' || kind === 'html-frag' || kind === 'svg-xml') {
		return {
			formatted: beautifyHtml(content),
			note: `Beautified ${FORMAT_META[kind].label} indentation`
		};
	}

	if (kind === 'csv') {
		const rows = parseCsvRows(content);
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

	const cleaned = content
		.replace(/\r\n/g, '\n')
		.split('\n')
		.map((line) => line.replace(/[ \t]+$/g, ''))
		.join('\n')
		.trimEnd();

	return {
		formatted: cleaned,
		note: `Cleaned whitespace (${FORMAT_META[kind].label})`
	};
}

export function analyzeHtmlDocument(content: string): HtmlAnalysis {
	const tagMatches = content.matchAll(/<\/?([a-zA-Z][a-zA-Z0-9:-]*)(?=[\s/>])/g);
	const uniqueSet = new Set<string>();
	let tagCount = 0;
	let scriptCount = 0;
	let styleCount = 0;
	let formCount = 0;
	let iframeCount = 0;

	for (const match of tagMatches) {
		const rawFull = match[0];
		const tagName = match[1].toLowerCase();
		const isClosing = rawFull.startsWith('</');
		if (!isClosing) {
			tagCount++;
			uniqueSet.add(tagName);
			if (tagName === 'script') scriptCount++;
			if (tagName === 'style') styleCount++;
			if (tagName === 'form') formCount++;
			if (tagName === 'iframe') iframeCount++;
		}
	}

	return {
		isFullDoc: /<!doctype\s+html/i.test(content) || /<html[\s>]/i.test(content),
		tagCount,
		scriptCount,
		styleCount,
		formCount,
		iframeCount,
		uniqueTags: Array.from(uniqueSet).slice(0, 12)
	};
}

export function extractBodyHtml(fullHtml: string): {
	hasWrapper: boolean;
	beforeBody: string;
	bodyContent: string;
	afterBody: string;
} {
	const match = fullHtml.match(/^([\s\S]*?<body\b[^>]*>)([\s\S]*?)(<\/body>[\s\S]*)$/i);
	if (!match) {
		return {
			hasWrapper: false,
			beforeBody: '',
			bodyContent: fullHtml,
			afterBody: ''
		};
	}
	return {
		hasWrapper: true,
		beforeBody: match[1],
		bodyContent: match[2],
		afterBody: match[3]
	};
}

export function mergeBodyHtml(originalHtml: string, nextBodyHtml: string): string {
	const parts = extractBodyHtml(originalHtml);
	if (!parts.hasWrapper) {
		return nextBodyHtml;
	}
	return `${parts.beforeBody}\n${nextBodyHtml}\n${parts.afterBody}`;
}

export function beautifyHtml(source: string): string {
	const trimmed = source.trim();
	if (!trimmed) return '';

	const placeholders: string[] = [];
	const protectedSource = trimmed.replace(
		/<(script|style|pre|textarea)\b[^>]*>[\s\S]*?<\/\1>/gi,
		(block) => {
			const idx = placeholders.length;
			placeholders.push(block.trim());
			return `\n<!--__JUTAK_RAW_BLOCK_${idx}__-->\n`;
		}
	);

	const tokens = protectedSource
		.replace(/>\s*</g, '>\n<')
		.split(/\n/)
		.map((line) => line.trim())
		.filter((line) => line.length > 0);

	const output: string[] = [];
	let indent = 0;

	for (const line of tokens) {
		const isPlaceholder = /^<!--__JUTAK_RAW_BLOCK_(\d+)__-->$/.exec(line);
		if (isPlaceholder) {
			const block = placeholders[Number(isPlaceholder[1])] ?? '';
			const pad = '  '.repeat(indent);
			const indentedBlock = block
				.split('\n')
				.map((bLine) => `${pad}${bLine}`)
				.join('\n');
			output.push(indentedBlock);
			continue;
		}

		const closingMatch = /^<\/([a-zA-Z0-9:-]+)>/.exec(line);
		if (closingMatch) {
			indent = Math.max(0, indent - 1);
			output.push(`${'  '.repeat(indent)}${line}`);
			continue;
		}

		output.push(`${'  '.repeat(indent)}${line}`);

		const openingMatch = /^<([!a-zA-Z][a-zA-Z0-9:-]*)(?=[\s/>])/.exec(line);
		if (openingMatch) {
			const tagName = openingMatch[1].toLowerCase();
			const selfClosing =
				line.endsWith('/>') ||
				line.startsWith('<!--') ||
				line.startsWith('<?') ||
				VOID_HTML_TAGS.has(tagName) ||
				RAW_BLOCK_TAGS.has(tagName);
			const closesOnSameLine = new RegExp(`</${tagName}>\\s*$`, 'i').test(line);

			if (!selfClosing && !closesOnSameLine) {
				indent++;
			}
		}
	}

	return output.join('\n');
}

export function escapeHtml(raw: string): string {
	return raw
		.replaceAll('&', '&amp;')
		.replaceAll('<', '&lt;')
		.replaceAll('>', '&gt;')
		.replaceAll('"', '&quot;')
		.replaceAll("'", '&#39;');
}

export function unescapeHtml(escaped: string): string {
	return escaped
		.replaceAll('&lt;', '<')
		.replaceAll('&gt;', '>')
		.replaceAll('&quot;', '"')
		.replaceAll('&#39;', "'")
		.replaceAll('&amp;', '&');
}

function renderInlineMarkdown(escapedLine: string): string {
	return escapedLine
		.replace(/`([^`]+)`/g, '<code>$1</code>')
		.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>')
		.replace(/\*([^*]+)\*/g, '<em>$1</em>')
		.replace(/~~([^~]+)~~/g, '<del>$1</del>')
		.replace(/\[([^\]]+)\]\(((?:https?:\/\/|\/|#)[^)]+)\)/g, '<a href="$2" target="_blank" rel="noopener noreferrer">$1</a>');
}

function renderMarkdownPreviewHtml(md: string): string {
	const lines = md.replace(/\r\n/g, '\n').split('\n');
	const html: string[] = [];
	let i = 0;

	while (i < lines.length) {
		const line = lines[i];
		const trimmed = line.trim();

		if (trimmed.startsWith('```')) {
			const lang = escapeHtml(trimmed.slice(3).trim());
			const codeLines: string[] = [];
			i++;
			while (i < lines.length && !lines[i].trim().startsWith('```')) {
				codeLines.push(escapeHtml(lines[i]));
				i++;
			}
			html.push(`<pre data-lang="${lang}"><code>${codeLines.join('\n')}</code></pre>`);
			i++;
			continue;
		}

		const heading = /^(#{1,6})\s+(.+)$/.exec(trimmed);
		if (heading) {
			const level = heading[1].length;
			html.push(`<h${level}>${renderInlineMarkdown(escapeHtml(heading[2]))}</h${level}>`);
			i++;
			continue;
		}

		if (/^(-{3,}|\*{3,})$/.test(trimmed)) {
			html.push('<hr />');
			i++;
			continue;
		}

		// Pipe table
		if (
			trimmed.startsWith('|') &&
			i + 1 < lines.length &&
			/^\|[\s:|-]+\|?$/.test(lines[i + 1].trim())
		) {
			const parseRow = (row: string) =>
				row
					.trim()
					.replace(/^\|/, '')
					.replace(/\|$/, '')
					.split('|')
					.map((c) => c.trim());

			const headers = parseRow(trimmed);
			i += 2;
			const bodyRows: string[][] = [];
			while (i < lines.length && lines[i].trim().startsWith('|')) {
				bodyRows.push(parseRow(lines[i]));
				i++;
			}
			const thead = `<thead><tr>${headers.map((h) => `<th>${renderInlineMarkdown(escapeHtml(h))}</th>`).join('')}</tr></thead>`;
			const tbody = `<tbody>${bodyRows.map((r) => `<tr>${r.map((c) => `<td>${renderInlineMarkdown(escapeHtml(c))}</td>`).join('')}</tr>`).join('')}</tbody>`;
			html.push(`<table>${thead}${tbody}</table>`);
			continue;
		}

		if (trimmed.startsWith('>')) {
			const quoteLines: string[] = [];
			while (i < lines.length && lines[i].trim().startsWith('>')) {
				quoteLines.push(renderInlineMarkdown(escapeHtml(lines[i].trim().replace(/^>\s?/, ''))));
				i++;
			}
			html.push(`<blockquote>${quoteLines.join('<br />')}</blockquote>`);
			continue;
		}

		if (/^[-*]\s+/.test(trimmed)) {
			const items: string[] = [];
			while (i < lines.length && /^[-*]\s+/.test(lines[i].trim())) {
				items.push(`<li>${renderInlineMarkdown(escapeHtml(lines[i].trim().replace(/^[-*]\s+/, '')))}</li>`);
				i++;
			}
			html.push(`<ul>${items.join('')}</ul>`);
			continue;
		}

		if (/^\d+\.\s+/.test(trimmed)) {
			const items: string[] = [];
			while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
				items.push(`<li>${renderInlineMarkdown(escapeHtml(lines[i].trim().replace(/^\d+\.\s+/, '')))}</li>`);
				i++;
			}
			html.push(`<ol>${items.join('')}</ol>`);
			continue;
		}

		if (trimmed.length === 0) {
			i++;
			continue;
		}

		html.push(`<p>${renderInlineMarkdown(escapeHtml(trimmed))}</p>`);
		i++;
	}

	return html.join('\n');
}

function renderCsvPreviewHtml(csv: string): string {
	const rows = parseCsvRows(csv);
	if (rows.length === 0) {
		return '<p style="opacity:0.65;font-family:monospace;">// Empty CSV table</p>';
	}
	const headers = rows[0];
	const body = rows.slice(1);
	const summary = `<div class="preview-pill">CSV TABLE · ${rows.length} ROWS · ${headers.length} COLS</div>`;
	const thead = `<thead><tr><th>#</th>${headers.map((h) => `<th>${escapeHtml(h)}</th>`).join('')}</tr></thead>`;
	const tbody = `<tbody>${body
		.map(
			(r, idx) =>
				`<tr><td class="row-idx">${idx + 1}</td>${headers.map((_, colIdx) => `<td>${escapeHtml(r[colIdx] ?? '')}</td>`).join('')}</tr>`
		)
		.join('')}</tbody>`;
	return `${summary}<table>${thead}${tbody}</table>`;
}

function renderXmlPreviewHtml(raw: string): string {
	const escaped = escapeHtml(raw);
	const highlighted = escaped
		.replace(/(&lt;!--[\s\S]*?--&gt;)/g, '<span class="c-comm">$1</span>')
		.replace(/(&lt;\?[\s\S]*?\?&gt;)/g, '<span class="c-kw">$1</span>')
		.replace(
			/(&lt;\/?)([a-zA-Z0-9:_-]+)([\s\S]*?)(\/?&gt;)/g,
			(_, open, tag, attrs, close) => {
				const coloredAttrs = attrs.replace(
					/([a-zA-Z0-9:_-]+)=(&quot;[^&]*?&quot;|&#39;[^&]*?&#39;)/g,
					'<span class="j-num">$1</span>=<span class="j-str">$2</span>'
				);
				return `<span class="c-punct">${open}</span><span class="j-key">${tag}</span>${coloredAttrs}<span class="c-punct">${close}</span>`;
			}
		);
	return `<div class="preview-pill">XML DOCUMENT TREE</div><pre class="code-pre">${highlighted}</pre>`;
}

function renderCssPreviewHtml(raw: string): string {
	const colorMatches = Array.from(
		new Set(
			raw.match(/#[0-9a-fA-F]{3,8}\b|rgba?\([^)]+\)|hsla?\([^)]+\)/g) ?? []
		)
	).slice(0, 14);

	const swatches =
		colorMatches.length > 0
			? `<div class="swatch-row">${colorMatches
					.map(
						(c) =>
							`<span class="swatch-chip"><span class="swatch-dot" style="background:${escapeHtml(c)}"></span><code>${escapeHtml(c)}</code></span>`
					)
					.join('')}</div>`
			: '';

	const highlighted = escapeHtml(raw)
		.replace(/(\/\*[\s\S]*?\*\/)/g, '<span class="c-comm">$1</span>')
		.replace(/([a-zA-Z-]+)(\s*:)/g, '<span class="j-key">$1</span>$2')
		.replace(/(#[0-9a-fA-F]{3,8}\b|\b\d+(?:\.\d+)?(?:px|rem|em|%|vh|vw|s|ms)?\b)/g, '<span class="j-num">$1</span>');

	return `<div class="preview-pill">CSS STYLESHEET · ${colorMatches.length} COLORS</div>${swatches}<pre class="code-pre">${highlighted}</pre>`;
}

function renderCodeHighlightedHtml(raw: string, label: string): string {
	const highlighted = escapeHtml(raw)
		.replace(/(\/\/[^\n]*|\/\*[\s\S]*?\*\/|#[^\n]*|--[^\n]*)/g, '<span class="c-comm">$1</span>')
		.replace(/(&quot;[^&]*?&quot;|&#39;[^&]*?&#39;|`[^`]*?`)/g, '<span class="j-str">$1</span>')
		.replace(
			/\b(const|let|var|function|async|await|return|import|export|from|if|else|for|while|class|interface|type|SELECT|FROM|WHERE|INSERT|INTO|VALUES|UPDATE|SET|DELETE|CREATE|TABLE|ORDER|BY|LIMIT|true|false|null|undefined)\b/g,
			'<span class="c-kw">$1</span>'
		)
		.replace(/\b(\d+(?:\.\d+)?)\b/g, '<span class="j-num">$1</span>');

	return `<div class="preview-pill">${escapeHtml(label)}</div><pre class="code-pre">${highlighted}</pre>`;
}

function extractMhtmlBody(raw: string): string | null {
	const htmlPart = /Content-Type:\s*text\/html[\s\S]*?\r?\n\r?\n([\s\S]*?)(?:\r?\n--[A-Za-z0-9_=-]+|$)/i.exec(
		raw
	);
	if (!htmlPart) return null;
	// Decode quoted-printable line wraps & =3D signs cleanly
	return htmlPart[1]
		.replace(/=\r?\n/g, '')
		.replace(/=([0-9A-Fa-f]{2})/g, (_, hex) => String.fromCharCode(parseInt(hex, 16)));
}

function extractTemplateMarkup(content: string): { isComponent: boolean; html: string } {
	// Vue SFC <template>...</template>
	const vueTpl = /<template\b[^>]*>([\s\S]*?)<\/template>/i.exec(content);
	if (vueTpl) {
		const styles = Array.from(content.matchAll(/<style\b[^>]*>[\s\S]*?<\/style>/gi))
			.map((m) => m[0])
			.join('\n');
		return { isComponent: true, html: `${styles}\n${vueTpl[1]}` };
	}

	// Astro frontmatter --- ... ---
	if (/^\s*---\s*\n[\s\S]*?\n---\s*\n/.test(content)) {
		const stripped = content.replace(/^\s*---\s*\n[\s\S]*?\n---\s*\n/, '');
		return { isComponent: true, html: stripped };
	}

	// PHP tags mixed with HTML
	if (/<\?(?:php|=)/i.test(content)) {
		const visualHtml = content.replace(
			/<\?(?:php|=)[\s\S]*?\?>/gi,
			'<span class="preview-pill">[PHP BLOCK]</span>'
		);
		return { isComponent: true, html: visualHtml };
	}

	return { isComponent: false, html: content };
}

function renderJsonPreviewHtml(raw: string): string {
	try {
		const parsed = JSON.parse(raw);
		const pretty = escapeHtml(JSON.stringify(parsed, null, 2));
		const rootSummary = Array.isArray(parsed)
			? `ARRAY (${parsed.length} items)`
			: typeof parsed === 'object' && parsed !== null
				? `OBJECT (${Object.keys(parsed).length} keys)`
				: typeof parsed;
		const highlighted = pretty
			.replace(/(&quot;[^&]*?&quot;)(\s*:)/g, '<span class="j-key">$1</span>$2')
			.replace(/:\s*(&quot;[^&]*?&quot;)/g, ': <span class="j-str">$1</span>')
			.replace(/:\s*(\b\d+(?:\.\d+)?\b)/g, ': <span class="j-num">$1</span>')
			.replace(/:\s*(\b(?:true|false|null)\b)/g, ': <span class="j-bool">$1</span>');
		return `<div class="preview-pill preview-ok">VALID JSON · ${rootSummary}</div><pre class="json-pre">${highlighted}</pre>`;
	} catch (err) {
		// Check NDJSON / JSONL (one JSON object per line)
		const lines = raw
			.split(/\r?\n/)
			.map((l) => l.trim())
			.filter(Boolean);
		if (lines.length >= 2) {
			try {
				const items = lines.map((line) => JSON.parse(line));
				const pretty = escapeHtml(JSON.stringify(items, null, 2));
				return `<div class="preview-pill preview-ok">VALID JSONL / NDJSON · ${items.length} RECORDS</div><pre class="json-pre">${pretty}</pre>`;
			} catch {
				// Fall through to invalid JSON
			}
		}
		const reason = err instanceof Error ? err.message : 'Syntax error';
		return `<div class="preview-pill preview-err">INVALID JSON · ${escapeHtml(reason)}</div><pre style="white-space:pre-wrap;">${escapeHtml(raw)}</pre>`;
	}
}

export function buildPreviewSrcDoc(
	content: string,
	darkCanvas: boolean,
	forcedFormat: FormatSelector = 'auto'
): string {
	const format = detectContentFormat(content, forcedFormat);
	const themeBg = darkCanvas ? '#061128' : '#ffffff';
	const themeFg = darkCanvas ? '#e6f4ff' : '#0f172a';
	const accent = darkCanvas ? '#38bdf8' : '#2563eb';
	const cyan = darkCanvas ? '#00e5ff' : '#0284c7';
	const surface = darkCanvas ? 'rgba(15, 32, 72, 0.85)' : '#f1f5f9';
	const border = darkCanvas ? 'rgba(56, 189, 248, 0.35)' : '#cbd5e1';

	const baseCss = `<style>
		html, body {
			margin: 0;
			padding: 16px;
			background: ${themeBg};
			color: ${themeFg};
			font-family: system-ui, -apple-system, 'Segoe UI', sans-serif;
			line-height: 1.55;
			word-break: break-word;
		}
		h1, h2, h3, h4 { color: ${cyan}; margin: 0.6em 0 0.35em; }
		a { color: ${accent}; }
		svg { max-width: 100%; height: auto; display: block; }
		img { max-width: 100%; height: auto; }
		blockquote {
			margin: 0.75rem 0;
			padding: 0.45rem 0.9rem;
			border-left: 3px solid ${cyan};
			background: ${surface};
		}
		pre, code {
			font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
			background: ${surface};
			padding: 0.15em 0.38em;
			border-radius: 4px;
		}
		pre { padding: 12px; overflow-x: auto; border: 1px solid ${border}; }
		.code-pre { white-space: pre-wrap; line-height: 1.55; font-size: 12.5px; }
		table { border-collapse: collapse; width: 100%; font-size: 0.9rem; }
		th, td { border: 1px solid ${border}; padding: 7px 10px; text-align: left; }
		th { background: ${surface}; color: ${cyan}; font-family: ui-monospace, monospace; font-size: 0.8rem; }
		.row-idx { opacity: 0.6; font-family: ui-monospace, monospace; width: 42px; }
		.preview-pill {
			display: inline-block;
			margin-bottom: 10px;
			padding: 4px 10px;
			border-radius: 999px;
			border: 1px solid ${border};
			background: ${surface};
			color: ${cyan};
			font-family: ui-monospace, monospace;
			font-size: 11px;
			font-weight: 700;
		}
		.preview-err { color: #fb7185; border-color: rgba(251, 113, 133, 0.55); }
		.swatch-row { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 10px; }
		.swatch-chip {
			display: inline-flex; align-items: center; gap: 6px;
			padding: 3px 8px; border-radius: 999px;
			border: 1px solid ${border}; background: ${surface}; font-size: 11px;
		}
		.swatch-dot { width: 12px; height: 12px; border-radius: 999px; border: 1px solid ${border}; }
		.j-key { color: ${cyan}; font-weight: 600; }
		.j-str { color: ${darkCanvas ? '#7dd3fc' : '#0369a1'}; }
		.j-num { color: ${darkCanvas ? '#34d399' : '#047857'}; }
		.j-bool { color: ${darkCanvas ? '#fbbf24' : '#b45309'}; font-weight: 600; }
		.c-kw { color: ${darkCanvas ? '#60a5fa' : '#1d4ed8'}; font-weight: 600; }
		.c-comm { color: ${darkCanvas ? '#64748b' : '#64748b'}; font-style: italic; }
		.c-punct { opacity: 0.7; }
	</style>`;

	if (!content.trim()) {
		return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body><p style="opacity:0.55;font-family:monospace;">// Preview buffer empty — choose a preset or type HTML, JSON, CSV, Markdown, YAML, XML, or plain text.</p></body></html>`;
	}

	if (format.kind === 'html-doc') {
		const mhtmlHtml = extractMhtmlBody(content);
		const docHtml = mhtmlHtml ?? content;
		const fallbackStyle = `<style>:where(html,body){background:${themeBg};color:${themeFg};font-family:system-ui,-apple-system,'Segoe UI',sans-serif;}</style>`;
		if (/<head\b[^>]*>/i.test(docHtml)) {
			return docHtml.replace(/<head\b[^>]*>/i, (tag) => `${tag}${fallbackStyle}`);
		}
		if (/<html\b[^>]*>/i.test(docHtml)) {
			return docHtml.replace(/<html\b[^>]*>/i, (tag) => `${tag}<head>${fallbackStyle}</head>`);
		}
		return `${fallbackStyle}${docHtml}`;
	}

	if (format.kind === 'svg-xml') {
		const isSvg = /^\s*(?:<\?xml[\s\S]*?\?>\s*)?<svg[\s>]/i.test(content);
		if (isSvg) {
			return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body><div class="preview-pill">SVG VECTOR RENDER</div>${content}</body></html>`;
		}
		return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body>${renderXmlPreviewHtml(content)}</body></html>`;
	}

	if (format.kind === 'html-frag') {
		const extracted = extractTemplateMarkup(content);
		return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body>${extracted.html}</body></html>`;
	}

	if (format.kind === 'csv') {
		return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body>${renderCsvPreviewHtml(content)}</body></html>`;
	}

	if (format.kind === 'markdown') {
		return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body>${renderMarkdownPreviewHtml(content)}</body></html>`;
	}

	if (format.kind === 'json') {
		return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body>${renderJsonPreviewHtml(content)}</body></html>`;
	}

	if (format.kind === 'css') {
		return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body>${renderCssPreviewHtml(content)}</body></html>`;
	}

	if (format.kind === 'yaml' || format.kind === 'code' || format.kind === 'sql') {
		return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body>${renderCodeHighlightedHtml(content, format.label)}</body></html>`;
	}

	return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body><div class="preview-pill">${escapeHtml(format.label)}</div><pre class="code-pre">${escapeHtml(content)}</pre></body></html>`;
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
	'Paste or type ANY format: HTML5, Rich HTML, JSON, CSV, Markdown (.md), XML/SVG, YAML, CSS, JS, SQL, or Plain Text...';

export function wrapHtml5Document(content: string): string {
	const body = content.trim() || '<p>Payload content</p>';
	const indentedBody = body
		.split('\n')
		.map((l) => `    ${l}`)
		.join('\n');
	return [
		'<!DOCTYPE html>',
		'<html lang="en">',
		'  <head>',
		'    <meta charset="UTF-8" />',
		'    <meta name="viewport" content="width=device-width, initial-scale=1.0" />',
		'    <title>JUTAK Payload</title>',
		'  </head>',
		'  <body>',
		indentedBody,
		'  </body>',
		'</html>'
	].join('\n');
}

export const EDITOR_PRESETS: EditorPreset[] = [
	{
		id: 'html5-full',
		label: 'HTML5 Doc (.html)',
		format: 'html-doc',
		description: 'Full HTML5 document with head, style, body & script',
		content: `<!DOCTYPE html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>JUTAK // HTML Payload</title>
    <style>
      body {
        margin: 0;
        padding: 2rem;
        background: #040b1c;
        color: #e0f2fe;
        font-family: system-ui, sans-serif;
      }
      .card {
        max-width: 640px;
        padding: 1.5rem;
        border: 1px solid #00e5ff;
        border-radius: 10px;
        background: rgba(10, 25, 60, 0.85);
      }
      .tag {
        color: #38bdf8;
        font-family: monospace;
      }
    </style>
  </head>
  <body>
    <section class="card">
      <p class="tag">[JUTAK_PAYLOAD // READY]</p>
      <h1>Universal HTML5 Template</h1>
      <p>Supports <strong>all HTML tags</strong>, JSON, CSV, Markdown, XML, YAML, CSS, SQL, and plain text.</p>
    </section>
    <script>
      console.log('JUTAK sandboxed template loaded');
    </script>
  </body>
</html>`
	},
	{
		id: 'html-fragment',
		label: 'HTML Fragment (.html)',
		format: 'html-frag',
		description: 'Clean HTML snippet with semantic tags & table',
		content: `<article>
  <h2>Cyberpunk Payload Summary</h2>
  <p>Universal editor accepts <strong>rich HTML</strong>, <em>inline attributes</em>, links, and raw markup.</p>
  <ul>
    <li>Target vector: <code>/attack</code></li>
    <li>Status: <mark>ARMED</mark></li>
  </ul>
  <table>
    <thead>
      <tr><th>Vector</th><th>Format</th><th>Status</th></tr>
    </thead>
    <tbody>
      <tr><td>Text Editor</td><td>HTML, JSON, CSV, MD, XML, YAML</td><td>Active</td></tr>
      <tr><td>File Uploader</td><td>Any MIME / Binary / Text</td><td>Independent</td></tr>
    </tbody>
  </table>
</article>`
	},
	{
		id: 'json-payload',
		label: 'JSON Data (.json)',
		format: 'json',
		description: 'Structured JSON data payload',
		content: `{
  "route": "/attack",
  "session": "text-editor",
  "accepts": ["html", "json", "csv", "markdown", "xml", "yaml", "css", "js", "sql", "text"],
  "config": {
    "theme": "cyberpunk-blue",
    "modes": ["dark", "light"],
    "verified": true,
    "maxRetries": 3
  }
}`
	},
	{
		id: 'csv-table',
		label: 'CSV Table (.csv)',
		format: 'csv',
		description: 'Comma-separated tabular dataset rendered as live table',
		content: `id,endpoint,method,format,status
1,/attack/html,POST,text/html,ready
2,/attack/json,POST,application/json,ready
3,/attack/csv,POST,text/csv,active
4,/attack/md,POST,text/markdown,ready`
	},
	{
		id: 'markdown-doc',
		label: 'Markdown (.md)',
		format: 'markdown',
		description: 'Markdown document with headings, table & code fence',
		content: `# JUTAK // Attack Spec

Markdown notes rendered live inside the **Cyberpunk Split Preview**.

## Supported Formats
- **HTML5 & Rich WYSIWYG**
- \`JSON\`, \`CSV\`, \`XML / SVG\`, \`YAML\`
- \`CSS\`, \`JavaScript\`, \`SQL\`, and Plain Text

| Module | Route | Mode |
| --- | --- | --- |
| Text Editor | /attack | Universal |
| File Uploader | /attack | Multi-MIME |

\`\`\`json
{ "status": "verified", "route": "/attack" }
\`\`\``
	},
	{
		id: 'xml-feed',
		label: 'XML Document (.xml)',
		format: 'svg-xml',
		description: 'Structured XML payload',
		content: `<?xml version="1.0" encoding="UTF-8"?>
<attackPayload route="/attack" version="1.0">
  <session mode="text-editor" />
  <targets>
    <target id="node-01" protocol="https">target.local</target>
    <target id="node-02" protocol="https">api.target.local</target>
  </targets>
</attackPayload>`
	},
	{
		id: 'svg-inline',
		label: 'SVG Vector (.svg)',
		format: 'svg-xml',
		description: 'Inline SVG graphic markup',
		content: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 280 90" width="280" height="90">
  <rect x="2" y="2" width="276" height="86" rx="10" fill="#061433" stroke="#00e5ff" stroke-width="2" />
  <text x="20" y="42" fill="#00e5ff" font-family="monospace" font-size="14" font-weight="bold">JUTAK // CYBER-BLUE</text>
  <text x="20" y="64" fill="#93c5fd" font-family="monospace" font-size="11">Inline SVG markup verified</text>
</svg>`
	},
	{
		id: 'yaml-config',
		label: 'YAML Config (.yml)',
		format: 'yaml',
		description: 'YAML configuration manifest',
		content: `service: jutak-attack-console
route: /attack
theme:
  palette: cyber-blue
  modes:
    - dark
    - light
editor:
  universal: true
  formats:
    - html
    - json
    - csv
    - markdown`
	},
	{
		id: 'css-sheet',
		label: 'CSS Stylesheet (.css)',
		format: 'css',
		description: 'CSS theme variables & card styles',
		content: `:root {
  --cyber-cyan: #00e5ff;
  --cyber-blue: #2563eb;
}

.cyber-card {
  border: 1px solid var(--cyber-cyan);
  background: rgba(8, 19, 44, 0.9);
  color: #e6f4ff;
  padding: 1rem 1.25rem;
}`
	},
	{
		id: 'sql-query',
		label: 'SQL Script (.sql)',
		format: 'sql',
		description: 'Structured SQL query snippet',
		content: `SELECT id, target_url, payload_format, created_at
FROM attack_sessions
WHERE payload_format IN ('html', 'json', 'csv', 'md')
ORDER BY created_at DESC
LIMIT 25;`
	},
	{
		id: 'plain-text',
		label: 'Plain Text (.txt)',
		format: 'text',
		description: 'Plain text notes or raw log',
		content: `JUTAK // UNIVERSAL TEXT BUFFER
Target: /attack
Notes:
- Accepts plain text, URLs, logs, configs, and raw payloads.
- Switch to SPLIT PREVIEW or RICH WYSIWYG anytime.`
	}
];
