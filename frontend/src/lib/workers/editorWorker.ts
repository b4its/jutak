import {
	analyzeEditorBuffer,
	computeSha256,
	convertContentBetweenFormats,
	formatContentByKind,
	minifyContentByKind,
	renderParsedPreviewSrcDoc,
	type DataAnalysis,
	type FormatInfo,
	type FormatKind,
	type FormatSelector,
	type ParsedPreviewDataset,
	type TextBufferMetrics
} from '#lib/utils/attackHelpers.ts';

export type EditorTransformOp = 'beautify' | 'minify' | 'convert';

export type EditorWorkerRequest =
	| {
			id: number;
			type: 'process';
			content: string;
			formatSelector: FormatSelector;
			darkCanvas: boolean;
			renderPreview: boolean;
			rowOffset: number;
			pageSize: number;
			computeHash: boolean;
	  }
	| {
			id: number;
			type: 'render-page';
			darkCanvas: boolean;
			rowOffset: number;
			pageSize: number;
	  }
	| {
			id: number;
			type: 'transform';
			op: EditorTransformOp;
			content: string;
			kind: FormatKind;
	  };

export type EditorWorkerResponse =
	| {
			id: number;
			type: 'processed';
			formatInfo: FormatInfo;
			analysis: DataAnalysis;
			metrics: TextBufferMetrics;
			sha256: string;
			previewSrcDoc: string | null;
			totalPreviewRows: number;
			totalPreviewCols: number;
			durationMs: number;
	  }
	| {
			id: number;
			type: 'page-rendered';
			ok: boolean;
			previewSrcDoc: string | null;
			totalPreviewRows: number;
			totalPreviewCols: number;
	  }
	| {
			id: number;
			type: 'transformed';
			op: EditorTransformOp;
			ok: boolean;
			content: string;
			targetKind: FormatKind;
			note: string;
	  };

interface CachedProcessState {
	content: string;
	formatSelector: FormatSelector;
	formatInfo: FormatInfo;
	analysis: DataAnalysis;
	dataset: ParsedPreviewDataset;
	metrics: TextBufferMetrics;
	sha256: string;
}

interface WorkerScopeLike {
	onmessage: ((event: MessageEvent<EditorWorkerRequest>) => void) | null;
	postMessage: (message: EditorWorkerResponse) => void;
}

const workerScope = globalThis as unknown as WorkerScopeLike;
let cached: CachedProcessState | null = null;

workerScope.onmessage = async (event: MessageEvent<EditorWorkerRequest>) => {
	const msg = event.data;

	if (msg.type === 'render-page') {
		if (!cached) {
			workerScope.postMessage({
				id: msg.id,
				type: 'page-rendered',
				ok: false,
				previewSrcDoc: null,
				totalPreviewRows: 0,
				totalPreviewCols: 0
			});
			return;
		}
		const previewSrcDoc = renderParsedPreviewSrcDoc(cached.dataset, msg.darkCanvas, {
			rowOffset: msg.rowOffset,
			maxRows: msg.pageSize,
			maxTreeItems: msg.pageSize
		});
		workerScope.postMessage({
			id: msg.id,
			type: 'page-rendered',
			ok: true,
			previewSrcDoc,
			totalPreviewRows: cached.dataset.loadedRows,
			totalPreviewCols: cached.dataset.loadedCols
		});
		return;
	}

	if (msg.type === 'transform') {
		if (msg.op === 'beautify') {
			const res = formatContentByKind(msg.content, msg.kind);
			workerScope.postMessage({
				id: msg.id,
				type: 'transformed',
				op: 'beautify',
				ok: !res.note.toLowerCase().includes('error'),
				content: res.formatted,
				targetKind: msg.kind,
				note: res.note
			});
			return;
		}
		if (msg.op === 'minify') {
			const res = minifyContentByKind(msg.content, msg.kind);
			workerScope.postMessage({
				id: msg.id,
				type: 'transformed',
				op: 'minify',
				ok: !res.note.toLowerCase().includes('error'),
				content: res.formatted,
				targetKind: msg.kind,
				note: res.note
			});
			return;
		}
		const conv = convertContentBetweenFormats(msg.content, msg.kind);
		workerScope.postMessage({
			id: msg.id,
			type: 'transformed',
			op: 'convert',
			ok: conv.ok,
			content: conv.converted,
			targetKind: conv.targetKind,
			note: conv.note
		});
		return;
	}

	const started = performance.now();
	const sameContent = cached !== null && cached.content === msg.content;
	const sameAll = sameContent && cached!.formatSelector === msg.formatSelector;

	let formatInfo: FormatInfo;
	let analysis: DataAnalysis;
	let dataset: ParsedPreviewDataset;
	let metrics: TextBufferMetrics;

	if (sameAll) {
		formatInfo = cached!.formatInfo;
		analysis = cached!.analysis;
		dataset = cached!.dataset;
		metrics = cached!.metrics;
	} else {
		const analyzed = analyzeEditorBuffer(msg.content, msg.formatSelector);
		formatInfo = analyzed.formatInfo;
		analysis = analyzed.analysis;
		dataset = analyzed.dataset;
		metrics = analyzed.metrics;
	}

	let sha256 = '';
	if (sameContent && cached!.sha256) {
		sha256 = cached!.sha256;
	} else if (msg.computeHash) {
		sha256 = await computeSha256(msg.content);
	}

	cached = {
		content: msg.content,
		formatSelector: msg.formatSelector,
		formatInfo,
		analysis,
		dataset,
		metrics,
		sha256
	};

	const previewSrcDoc = msg.renderPreview
		? renderParsedPreviewSrcDoc(dataset, msg.darkCanvas, {
				rowOffset: msg.rowOffset,
				maxRows: msg.pageSize,
				maxTreeItems: msg.pageSize
			})
		: null;

	const durationMs = Math.round((performance.now() - started) * 10) / 10;
	workerScope.postMessage({
		id: msg.id,
		type: 'processed',
		formatInfo,
		analysis,
		metrics,
		sha256,
		previewSrcDoc,
		totalPreviewRows: dataset.loadedRows,
		totalPreviewCols: dataset.loadedCols,
		durationMs
	});
};
