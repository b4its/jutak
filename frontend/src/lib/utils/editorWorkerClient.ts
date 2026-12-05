import {
	analyzeEditorBuffer,
	auditDatasetLinks,
	computeSha256,
	convertContentBetweenFormats,
	deduplicateContentByLink,
	findCanonicalClaimInDataset,
	formatContentByKind,
	minifyContentByKind,
	renderParsedPreviewSrcDoc,
	type CanonicalClaimMatch,
	type DataAnalysis,
	type DatasetLinkAudit,
	type FormatInfo,
	type FormatKind,
	type FormatSelector,
	type ParsedPreviewDataset,
	type TextBufferMetrics
} from '#lib/utils/attackHelpers.ts';
import type {
	EditorTransformOp,
	EditorWorkerRequest,
	EditorWorkerResponse
} from '#lib/workers/editorWorker.ts';

export interface EditorProcessOutcome {
	stale: boolean;
	formatInfo: FormatInfo;
	analysis: DataAnalysis;
	metrics: TextBufferMetrics;
	sha256: string;
	previewSrcDoc: string | null;
	totalPreviewRows: number;
	totalPreviewCols: number;
	durationMs: number;
	linkAudit: DatasetLinkAudit;
}

export interface EditorLinkAuditOutcome {
	stale: boolean;
	ok: boolean;
	linkAudit: DatasetLinkAudit | null;
}

export interface EditorPageOutcome {
	stale: boolean;
	ok: boolean;
	previewSrcDoc: string | null;
	totalPreviewRows: number;
	totalPreviewCols: number;
}

export interface EditorTransformOutcome {
	op: EditorTransformOp;
	ok: boolean;
	content: string;
	targetKind: FormatKind;
	note: string;
}

export function createEditorWorkerClient() {
	let worker: Worker | null = null;
	let seq = 0;
	let latestProcessId = 0;
	let latestRenderId = 0;
	let latestAuditId = 0;
	const pending = new Map<number, (resp: EditorWorkerResponse) => void>();
	let syncFallbackCache: {
		content: string;
		formatSelector: FormatSelector;
		dataset: ParsedPreviewDataset;
	} | null = null;

	function ensureWorker(): Worker | null {
		if (worker) return worker;
		if (typeof Worker === 'undefined') return null;
		try {
			worker = new Worker(new URL('../workers/editorWorker.ts', import.meta.url), {
				type: 'module'
			});
			worker.onmessage = (event: MessageEvent<EditorWorkerResponse>) => {
				const resolver = pending.get(event.data.id);
				if (resolver) {
					pending.delete(event.data.id);
					resolver(event.data);
				}
			};
			worker.onerror = () => {
				for (const resolver of pending.values()) {
					// Resolve pending requests via fallback rejection if worker crashes
					resolver({
						id: -1,
						type: 'page-rendered',
						ok: false,
						previewSrcDoc: null,
						totalPreviewRows: 0,
						totalPreviewCols: 0
					});
				}
				pending.clear();
				worker?.terminate();
				worker = null;
			};
			return worker;
		} catch {
			return null;
		}
	}

	function callWorker(req: EditorWorkerRequest): Promise<EditorWorkerResponse> | null {
		const w = ensureWorker();
		if (!w) return null;
		return new Promise((resolve) => {
			pending.set(req.id, resolve);
			w.postMessage(req);
		});
	}

	return {
		async processBuffer(params: {
			content: string;
			formatSelector: FormatSelector;
			darkCanvas: boolean;
			renderPreview: boolean;
			rowOffset: number;
			pageSize: number;
			computeHash: boolean;
			linkColumn?: string;
			respectRejectedStatus?: boolean;
		}): Promise<EditorProcessOutcome> {
			const id = ++seq;
			latestProcessId = id;

			const promise = callWorker({ id, type: 'process', ...params });
			if (promise) {
				const resp = await promise;
				if (resp.type === 'processed') {
					return {
						stale: id !== latestProcessId,
						formatInfo: resp.formatInfo,
						analysis: resp.analysis,
						metrics: resp.metrics,
						sha256: resp.sha256,
						previewSrcDoc: resp.previewSrcDoc,
						totalPreviewRows: resp.totalPreviewRows,
						totalPreviewCols: resp.totalPreviewCols,
						durationMs: resp.durationMs,
						linkAudit: resp.linkAudit
					};
				}
			}

			// Synchronous fallback when Worker is unavailable (SSR / restricted env)
			const started = performance.now();
			const analyzed = analyzeEditorBuffer(params.content, params.formatSelector);
			syncFallbackCache = {
				content: params.content,
				formatSelector: params.formatSelector,
				dataset: analyzed.dataset
			};
			const sha256 = params.computeHash ? await computeSha256(params.content) : '';
			const previewSrcDoc = params.renderPreview
				? renderParsedPreviewSrcDoc(analyzed.dataset, params.darkCanvas, {
						rowOffset: params.rowOffset,
						maxRows: params.pageSize,
						maxTreeItems: params.pageSize
					})
				: null;
			const linkAudit = auditDatasetLinks(analyzed.dataset, {
				column: params.linkColumn,
				respectRejectedStatus: params.respectRejectedStatus
			});
			return {
				stale: id !== latestProcessId,
				formatInfo: analyzed.formatInfo,
				analysis: analyzed.analysis,
				metrics: analyzed.metrics,
				sha256,
				previewSrcDoc,
				totalPreviewRows: analyzed.dataset.loadedRows,
				totalPreviewCols: analyzed.dataset.loadedCols,
				durationMs: Math.round((performance.now() - started) * 10) / 10,
				linkAudit
			};
		},

		async auditLinks(params: {
			content: string;
			formatSelector: FormatSelector;
			linkColumn?: string;
			respectRejectedStatus?: boolean;
		}): Promise<EditorLinkAuditOutcome> {
			const id = ++seq;
			latestAuditId = id;

			const promise = callWorker({
				id,
				type: 'audit-links',
				linkColumn: params.linkColumn,
				respectRejectedStatus: params.respectRejectedStatus
			});
			if (promise) {
				const resp = await promise;
				if (resp.type === 'links-audited') {
					return {
						stale: id !== latestAuditId,
						ok: resp.ok,
						linkAudit: resp.linkAudit
					};
				}
			}

			if (
				!syncFallbackCache ||
				syncFallbackCache.content !== params.content ||
				syncFallbackCache.formatSelector !== params.formatSelector
			) {
				const analyzed = analyzeEditorBuffer(params.content, params.formatSelector);
				syncFallbackCache = {
					content: params.content,
					formatSelector: params.formatSelector,
					dataset: analyzed.dataset
				};
			}
			const linkAudit = auditDatasetLinks(syncFallbackCache.dataset, {
				column: params.linkColumn,
				respectRejectedStatus: params.respectRejectedStatus
			});
			return {
				stale: id !== latestAuditId,
				ok: true,
				linkAudit
			};
		},

		async renderPage(params: {
			content: string;
			formatSelector: FormatSelector;
			darkCanvas: boolean;
			rowOffset: number;
			pageSize: number;
		}): Promise<EditorPageOutcome> {
			const id = ++seq;
			latestRenderId = id;

			const promise = callWorker({
				id,
				type: 'render-page',
				darkCanvas: params.darkCanvas,
				rowOffset: params.rowOffset,
				pageSize: params.pageSize
			});
			if (promise) {
				const resp = await promise;
				if (resp.type === 'page-rendered') {
					return {
						stale: id !== latestRenderId,
						ok: resp.ok,
						previewSrcDoc: resp.previewSrcDoc,
						totalPreviewRows: resp.totalPreviewRows,
						totalPreviewCols: resp.totalPreviewCols
					};
				}
			}

			if (
				!syncFallbackCache ||
				syncFallbackCache.content !== params.content ||
				syncFallbackCache.formatSelector !== params.formatSelector
			) {
				const analyzed = analyzeEditorBuffer(params.content, params.formatSelector);
				syncFallbackCache = {
					content: params.content,
					formatSelector: params.formatSelector,
					dataset: analyzed.dataset
				};
			}
			const previewSrcDoc = renderParsedPreviewSrcDoc(syncFallbackCache.dataset, params.darkCanvas, {
				rowOffset: params.rowOffset,
				maxRows: params.pageSize,
				maxTreeItems: params.pageSize
			});
			return {
				stale: id !== latestRenderId,
				ok: true,
				previewSrcDoc,
				totalPreviewRows: syncFallbackCache.dataset.loadedRows,
				totalPreviewCols: syncFallbackCache.dataset.loadedCols
			};
		},

		async checkCandidateLink(params: {
			content: string;
			formatSelector: FormatSelector;
			candidate: string;
			linkColumn?: string;
			respectRejectedStatus?: boolean;
		}): Promise<{ ok: boolean; match: CanonicalClaimMatch }> {
			const id = ++seq;
			const promise = callWorker({
				id,
				type: 'check-link',
				candidate: params.candidate,
				linkColumn: params.linkColumn,
				respectRejectedStatus: params.respectRejectedStatus
			});
			if (promise) {
				const resp = await promise;
				if (resp.type === 'link-checked') {
					return { ok: resp.ok, match: resp.match };
				}
			}

			if (
				!syncFallbackCache ||
				syncFallbackCache.content !== params.content ||
				syncFallbackCache.formatSelector !== params.formatSelector
			) {
				const analyzed = analyzeEditorBuffer(params.content, params.formatSelector);
				syncFallbackCache = {
					content: params.content,
					formatSelector: params.formatSelector,
					dataset: analyzed.dataset
				};
			}
			const match = findCanonicalClaimInDataset(syncFallbackCache.dataset, params.candidate, {
				column: params.linkColumn,
				respectRejectedStatus: params.respectRejectedStatus
			});
			return { ok: true, match };
		},

		async transformBuffer(params: {
			op: EditorTransformOp;
			content: string;
			kind: FormatKind;
			linkColumn?: string;
			respectRejectedStatus?: boolean;
		}): Promise<EditorTransformOutcome> {
			const id = ++seq;
			const promise = callWorker({ id, type: 'transform', ...params });
			if (promise) {
				const resp = await promise;
				if (resp.type === 'transformed') {
					return {
						op: resp.op,
						ok: resp.ok,
						content: resp.content,
						targetKind: resp.targetKind,
						note: resp.note
					};
				}
			}

			if (params.op === 'beautify') {
				const res = formatContentByKind(params.content, params.kind);
				return {
					op: 'beautify',
					ok: !res.note.toLowerCase().includes('error'),
					content: res.formatted,
					targetKind: params.kind,
					note: res.note
				};
			}
			if (params.op === 'minify') {
				const res = minifyContentByKind(params.content, params.kind);
				return {
					op: 'minify',
					ok: !res.note.toLowerCase().includes('error'),
					content: res.formatted,
					targetKind: params.kind,
					note: res.note
				};
			}
			if (params.op === 'dedup-links') {
				const deduped = deduplicateContentByLink(params.content, params.kind, {
					column: params.linkColumn,
					respectRejectedStatus: params.respectRejectedStatus
				});
				return {
					op: 'dedup-links',
					ok: deduped.ok,
					content: deduped.content,
					targetKind: params.kind,
					note: deduped.note
				};
			}
			const conv = convertContentBetweenFormats(params.content, params.kind);
			return {
				op: 'convert',
				ok: conv.ok,
				content: conv.converted,
				targetKind: conv.targetKind,
				note: conv.note
			};
		},

		dispose() {
			pending.clear();
			worker?.terminate();
			worker = null;
		}
	};
}
