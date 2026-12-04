export type AttackSessionMode = 'editor' | 'uploader';

export type EditorMode = 'source' | 'split' | 'rich';

export type FormatKind =
	| 'html-doc'
	| 'html-frag'
	| 'svg-xml'
	| 'json'
	| 'markdown'
	| 'code'
	| 'text';

export interface FormatInfo {
	kind: FormatKind;
	label: string;
}

export interface AttachedFileAnalysis extends HtmlAnalysis {
	formatLabel: string;
	isBinaryLikely: boolean;
	lineCount: number;
	inspected: boolean;
}

export interface AttachedFileItem {
	id: string;
	file: File;
	name: string;
	size: number;
	type: string;
	extension: string;
	sha256: string;
	addedAt: string;
	analysis: AttachedFileAnalysis;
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
	description: string;
	content: string;
}

export interface HtmlSnippetButton {
	label: string;
	title: string;
	openTag: string;
	closeTag: string;
	placeholder: string;
}

export const HTML_TAG_SNIPPETS: HtmlSnippetButton[] = [
	{
		label: '<div>',
		title: 'Wrap or insert <div>',
		openTag: '<div>',
		closeTag: '</div>',
		placeholder: 'content'
	},
	{
		label: '<section>',
		title: 'Insert <section>',
		openTag: '<section>\n  ',
		closeTag: '\n</section>',
		placeholder: '<h2>Title</h2>'
	},
	{
		label: '<a>',
		title: 'Insert <a> hyperlink',
		openTag: '<a href="https://">',
		closeTag: '</a>',
		placeholder: 'link'
	},
	{
		label: '<style>',
		title: 'Insert <style> CSS block',
		openTag: '<style>\n  ',
		closeTag: '\n</style>',
		placeholder: 'body { color: #e0f2fe; }'
	},
	{
		label: '<script>',
		title: 'Insert <script> JS block',
		openTag: '<script>\n  ',
		closeTag: '\n</script>',
		placeholder: "console.log('ready');"
	},
	{
		label: '<form>',
		title: 'Insert <form> block',
		openTag: '<form action="" method="POST">\n  ',
		closeTag: '\n</form>',
		placeholder: '<input type="text" name="payload" />'
	},
	{
		label: '<!-- -->',
		title: 'Insert HTML comment',
		openTag: '<!-- ',
		closeTag: ' -->',
		placeholder: 'comment'
	}
];

const TEXT_EXTENSIONS = new Set([
	'html',
	'htm',
	'xhtml',
	'shtml',
	'txt',
	'md',
	'markdown',
	'json',
	'jsonl',
	'xml',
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
		mimeType.includes('yaml')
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

export async function inspectUploadedFile(file: File): Promise<AttachedFileAnalysis> {
	const maxInspectBytes = 2 * 1024 * 1024;
	const textCandidate = isLikelyTextExtension(file.name, file.type);

	if (file.size > maxInspectBytes && !textCandidate) {
		return {
			isFullDoc: false,
			tagCount: 0,
			scriptCount: 0,
			styleCount: 0,
			formCount: 0,
			iframeCount: 0,
			uniqueTags: [],
			formatLabel: 'LARGE BINARY',
			isBinaryLikely: true,
			lineCount: 0,
			inspected: false
		};
	}

	try {
		const { text, isBinaryLikely } = await readFileAsTextSmart(file);
		if (isBinaryLikely) {
			return {
				isFullDoc: false,
				tagCount: 0,
				scriptCount: 0,
				styleCount: 0,
				formCount: 0,
				iframeCount: 0,
				uniqueTags: [],
				formatLabel: 'BINARY',
				isBinaryLikely: true,
				lineCount: 0,
				inspected: true
			};
		}
		const fmt = detectContentFormat(text, getFileExtension(file.name).toLowerCase());
		const html = analyzeHtmlDocument(text);
		return {
			...html,
			formatLabel: fmt.label,
			isBinaryLikely: false,
			lineCount: text === '' ? 0 : text.split('\n').length,
			inspected: true
		};
	} catch {
		return {
			isFullDoc: false,
			tagCount: 0,
			scriptCount: 0,
			styleCount: 0,
			formCount: 0,
			iframeCount: 0,
			uniqueTags: [],
			formatLabel: 'UNREADABLE',
			isBinaryLikely: true,
			lineCount: 0,
			inspected: false
		};
	}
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

export function detectContentFormat(content: string, preferredHint?: string): FormatInfo {
	const trimmed = content.trim();
	if (!trimmed) {
		return { kind: 'text', label: 'EMPTY BUFFER' };
	}

	if (/^<!doctype\s+html/i.test(trimmed) || /<html[\s>]/i.test(trimmed)) {
		return { kind: 'html-doc', label: 'HTML5 DOC' };
	}

	if (/^<\?xml/i.test(trimmed) || /^<svg[\s>]/i.test(trimmed)) {
		return { kind: 'svg-xml', label: 'XML / SVG' };
	}

	if (trimmed.startsWith('{') || trimmed.startsWith('[')) {
		try {
			JSON.parse(trimmed);
			return { kind: 'json', label: 'JSON' };
		} catch {
			// Fall through to HTML/text detection
		}
	}

	if (/<[a-zA-Z!/?][^>]*>/.test(trimmed)) {
		return { kind: 'html-frag', label: 'HTML FRAGMENT' };
	}

	if (
		/^(#{1,6}\s|```|\-\s|\*\s|\d+\.\s|>\s)/m.test(trimmed) &&
		preferredHint !== 'text'
	) {
		return { kind: 'markdown', label: 'MARKDOWN / TEXT' };
	}

	if (/\b(const|let|function|import|export|SELECT|FROM|WHERE)\b/.test(trimmed)) {
		return { kind: 'code', label: 'CODE / SCRIPT' };
	}

	return { kind: 'text', label: 'PLAIN TEXT' };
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

	// Preserve raw blocks such as script, style, pre, textarea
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
				.map((bLine, i) => (i === 0 ? `${pad}${bLine}` : `${pad}${bLine}`))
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

export function buildPreviewSrcDoc(content: string, darkCanvas: boolean): string {
	const format = detectContentFormat(content);
	const themeBg = darkCanvas ? '#061128' : '#ffffff';
	const themeFg = darkCanvas ? '#e6f4ff' : '#0f172a';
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
		a { color: ${darkCanvas ? '#38bdf8' : '#2563eb'}; }
		pre, code {
			font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
			background: ${darkCanvas ? 'rgba(15, 23, 42, 0.85)' : '#f1f5f9'};
			padding: 0.15em 0.35em;
			border-radius: 4px;
		}
		pre { padding: 12px; overflow-x: auto; }
		table { border-collapse: collapse; width: 100%; }
		th, td { border: 1px solid ${darkCanvas ? 'rgba(56, 189, 248, 0.35)' : '#cbd5e1'}; padding: 8px; text-align: left; }
	</style>`;

	if (!content.trim()) {
		return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body><p style="opacity:0.55;font-family:monospace;">// Preview buffer empty — start typing HTML, code, or text.</p></body></html>`;
	}

	if (format.kind === 'html-doc') {
		const fallbackStyle = `<style>:where(html,body){background:${themeBg};color:${themeFg};font-family:system-ui,-apple-system,'Segoe UI',sans-serif;}</style>`;
		if (/<head\b[^>]*>/i.test(content)) {
			return content.replace(/<head\b[^>]*>/i, (tag) => `${tag}${fallbackStyle}`);
		}
		if (/<html\b[^>]*>/i.test(content)) {
			return content.replace(/<html\b[^>]*>/i, (tag) => `${tag}<head>${fallbackStyle}</head>`);
		}
		return `${fallbackStyle}${content}`;
	}

	if (format.kind === 'html-frag' || format.kind === 'svg-xml') {
		return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body>${content}</body></html>`;
	}

	return `<!doctype html><html><head><meta charset="utf-8" />${baseCss}</head><body><pre style="white-space:pre-wrap;">${escapeHtml(content)}</pre></body></html>`;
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
	'Paste or type ANY HTML (<!DOCTYPE html>, <div>, <style>, <script>, <svg>, <form>), Markdown, JSON, or plain text here...';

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
		label: 'HTML5 Doc',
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
      <p>Supports <strong>all HTML tags</strong>, styles, forms, scripts, SVG, and plain text.</p>
    </section>
    <script>
      console.log('JUTAK sandboxed template loaded');
    </script>
  </body>
</html>`
	},
	{
		id: 'html-fragment',
		label: 'HTML Fragment',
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
      <tr><td>File Bay</td><td>Any MIME / Binary / Text</td><td>Ready</td></tr>
      <tr><td>Text Editor</td><td>All HTML &amp; Universal Text</td><td>Active</td></tr>
    </tbody>
  </table>
</article>`
	},
	{
		id: 'form-snippet',
		label: 'HTML Form',
		description: 'Form & input controls snippet',
		content: `<form action="/submit" method="POST">
  <fieldset>
    <legend>Target Parameters</legend>
    <label for="endpoint">Target URL</label>
    <input id="endpoint" name="endpoint" type="url" placeholder="https://example.target/path" required />
    <button type="submit">Send Payload</button>
  </fieldset>
</form>`
	},
	{
		id: 'svg-inline',
		label: 'SVG Vector',
		description: 'Inline SVG graphic markup',
		content: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 280 90" width="280" height="90">
  <rect x="2" y="2" width="276" height="86" rx="10" fill="#061433" stroke="#00e5ff" stroke-width="2" />
  <text x="20" y="42" fill="#00e5ff" font-family="monospace" font-size="14" font-weight="bold">JUTAK // CYBER-BLUE</text>
  <text x="20" y="64" fill="#93c5fd" font-family="monospace" font-size="11">Inline SVG markup verified</text>
</svg>`
	},
	{
		id: 'json-payload',
		label: 'JSON Payload',
		description: 'Structured JSON data payload',
		content: `{
  "route": "/attack",
  "mode": "universal",
  "accepts": ["html", "rich-text", "plain-text", "json", "xml", "files"],
  "metadata": {
    "theme": "cyberpunk-blue-terminal",
    "ready": true
  }
}`
	}
];
