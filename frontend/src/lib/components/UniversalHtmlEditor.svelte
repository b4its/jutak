<script lang="ts">
	import { getContext, onDestroy, onMount, tick, untrack } from 'svelte';
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import PreviewPaginationBar from '#lib/components/PreviewPaginationBar.svelte';
	import PreviewProgressBar from '#lib/components/PreviewProgressBar.svelte';
	import type { ToastLevel } from '#lib/components/CyberToastStack.svelte';
	import {
		EDITOR_PRESETS,
		FORMAT_OPTIONS,
		SOURCE_PLACEHOLDER,
		buildLineStartOffsets,
		computeCursorLineCol,
		detectContentFormat,
		findLineIndexForOffset,
		formatBytes,
		generateHashedFilename,
		getSnippetsForFormat,
		hasNonWhitespace,
		type CanonicalClaimMatch,
		type DataAnalysis,
		type DatasetLinkAudit,
		type EditorAnalysisSnapshot,
		type EditorMode,
		type FormatInfo,
		type FormatSelector,
		type TextBufferMetrics
	} from '#lib/utils/attackHelpers.ts';
	import { createEditorWorkerClient } from '#lib/utils/editorWorkerClient.ts';

	interface Props {
		value?: string;
		activeFilename?: string | null;
		theme?: 'dark' | 'light';
		formatSelector?: FormatSelector;
		onLog?: (category: string, message: string) => void;
		onSubmitToMedia?: () => void;
		onSnapshotChange?: (snapshot: EditorAnalysisSnapshot) => void;
	}

	type BufferWindowMode = 'direct' | 'line-window' | 'char-window';

	let {
		value = $bindable(''),
		activeFilename = null,
		theme = 'dark',
		formatSelector = $bindable<FormatSelector>('auto'),
		onLog,
		onSubmitToMedia,
		onSnapshotChange
	}: Props = $props();

	const LINE_HEIGHT_PX = 21;
	const LARGE_MINIFIED_LINE_THRESHOLD = 250_000;
	const DIRECT_EDITOR_MAX_BYTES = 256 * 1024;
	const DIRECT_EDITOR_MAX_LINES = 4_000;
	const SINGLE_LINE_CHAR_THRESHOLD = 160_000;
	const WINDOW_LINE_COUNT = 400;
	const CHAR_WINDOW_SIZE = 128 * 1024;
	const WINDOW_COMMIT_DEBOUNCE_MS = 120;

	const workerClient = createEditorWorkerClient();

	let mode = $state<EditorMode>('split');
	let sourceEl: HTMLTextAreaElement | null = $state(null);

	let cursorLine = $state(1);
	let cursorCol = $state(1);
	let copied = $state(false);
	let canvasOverride: boolean | null = $state(null);
	let lastThemeProp: 'dark' | 'light' = untrack(() => theme);
	let previewDark = $derived(canvasOverride ?? theme === 'dark');

	// Virtualized gutter viewport state (bounded to fixed code-frame height)
	let scrollTopPx = $state(0);
	let viewportHeightPx = $state(440);

	// Split preview pagination state
	let previewPageSize = $state(250);
	let previewPage = $state(0);

	// Windowed backing buffer state so <textarea> stays <= ~150 KB (~3ms/keystroke)
	let windowMode = $state<BufferWindowMode>('direct');
	let sliceText = $state('');
	let sliceLineCount = $state(1);
	let loadedSliceLineCount = $state(1);
	let loadedSliceLength = $state(0);
	let loadedFullLength = $state(0);
	let totalBufferLines = $state(1);
	let maxBufferLineLength = $state(0);
	let windowStartLine = $state(0);
	let windowStartChar = $state(0);
	let charWindowStartLine = $state(1);
	let windowDirty = $state(false);
	let gotoLineInput = $state<string | number>('');

	let lineOffsets: Int32Array = new Int32Array([0]);
	let slicePrefix = '';
	let sliceJoiner = '';
	let sliceSuffix = '';
	let lastCommittedFullValue: string | null = null;
	let commitTimer: number | null = null;

	// Off-main-thread worker-computed state
	let workerFormatInfo = $state<FormatInfo>(
		untrack(() => detectContentFormat(value, formatSelector))
	);
	let workerAnalysis = $state<DataAnalysis>({
		valid: false,
		formatKind: 'json',
		formatLabel: 'ANALYZING...',
		recordCount: 0,
		fieldCount: 0,
		fields: [],
		lineCount: 0,
		isBinaryLikely: false
	});
	let workerMetrics = $state<TextBufferMetrics>({
		lineCount: 1,
		wordCount: 0,
		byteCount: 0,
		maxLineLength: 0
	});
	let workerSha256 = $state('calculating...');
	let workerLinkAudit = $state<DatasetLinkAudit | null>(null);
	let activeLinkColumn = 'auto';
	let activeRespectRejected = false;
	let previewSrcDoc = $state('');
	let totalPreviewRows = $state(0);
	let isProcessing = $state(false);
	let showBusyBanner = $state(false);
	let isTransforming = $state(false);
	let transformLabel = $state('');

	let debounceTimer: number | null = null;
	let busyIndicatorTimer: number | null = null;
	let scrollRafId: number | null = null;
	let cursorRafId: number | null = null;
	let resizeObserver: ResizeObserver | null = null;
	let lastWorkerBufferRef: string | null = null;
	let lastProcessedHint: FormatSelector | null = null;
	let lastRenderedPageKey = '';

	// O(1) derived flags and metrics
	let formatInfo = $derived(
		isProcessing || windowDirty ? detectContentFormat(slicePrefix ? slicePrefix : sliceText, formatSelector) : workerFormatInfo
	);
	let activeSnippets = $derived(getSnippetsForFormat(formatInfo.kind));
	let hasAnyContent = $derived(
		hasNonWhitespace(sliceText) || hasNonWhitespace(slicePrefix) || hasNonWhitespace(sliceSuffix)
	);
	let hasAnyBytes = $derived(
		sliceText.length > 0 || slicePrefix.length > 0 || sliceSuffix.length > 0
	);
	let lineCount = $derived.by(() => {
		const base = isProcessing ? totalBufferLines : workerMetrics.lineCount;
		return windowDirty ? Math.max(1, base + (sliceLineCount - loadedSliceLineCount)) : base;
	});
	let byteCount = $derived.by(() => {
		const base = isProcessing ? loadedFullLength : workerMetrics.byteCount;
		return windowDirty ? Math.max(0, base + (sliceText.length - loadedSliceLength)) : base;
	});
	let wordCount = $derived(workerMetrics.wordCount);
	let hasHugeSingleLine = $derived(
		Math.max(maxBufferLineLength, workerMetrics.maxLineLength) >= LARGE_MINIFIED_LINE_THRESHOLD &&
			totalBufferLines <= 20
	);

	let windowBaseLine = $derived(
		windowMode === 'line-window'
			? windowStartLine + 1
			: windowMode === 'char-window'
				? charWindowStartLine
				: 1
	);
	let windowEndLineDisplay = $derived(Math.min(lineCount, windowBaseLine + sliceLineCount - 1));
	let charWindowEnd = $derived(windowStartChar + sliceText.length);
	let maxLineWindowStart = $derived(Math.max(0, totalBufferLines - WINDOW_LINE_COUNT));
	let maxCharWindowStart = $derived(Math.max(0, loadedFullLength - CHAR_WINDOW_SIZE));

	// Virtualized line numbers (~20-35 DOM elements strictly clamped to viewport height)
	let windowLineTotal = $derived(Math.max(1, sliceLineCount));
	let gutterDigits = $derived(Math.max(2, String(Math.max(lineCount, windowBaseLine + windowLineTotal)).length));
	let gutterWidthPx = $derived(Math.max(44, gutterDigits * 9 + 18));
	let clampedViewportPx = $derived(Math.min(Math.max(viewportHeightPx, 240), 700));
	let firstVisibleLocalLine = $derived(Math.max(1, Math.floor(scrollTopPx / LINE_HEIGHT_PX) + 1));
	let visibleLineCount = $derived(Math.max(12, Math.ceil(clampedViewportPx / LINE_HEIGHT_PX) + 3));
	let endVisibleLocalLine = $derived(
		Math.min(windowLineTotal, firstVisibleLocalLine + visibleLineCount - 1)
	);
	let gutterOffsetPx = $derived(-(scrollTopPx % LINE_HEIGHT_PX));
	let visibleLineNumbers = $derived.by(() => {
		const count = Math.max(0, endVisibleLocalLine - firstVisibleLocalLine + 1);
		const startNum = windowBaseLine + firstVisibleLocalLine - 1;
		return Array.from({ length: count }, (_, idx) => startNum + idx);
	});

	const toastCtx = getContext<{
		push: (input: { level?: ToastLevel; title: string; message: string; durationMs?: number }) => void;
	} | undefined>('jutak-toast');

	function emitLog(category: string, msg: string) {
		onLog?.(category, msg);
	}

	function notify(level: ToastLevel, title: string, message: string) {
		toastCtx?.push({ level, title, message });
	}

	function countNewlineLines(text: string): number {
		let count = 1;
		let pos = 0;
		while (true) {
			const nl = text.indexOf('\n', pos);
			if (nl === -1) break;
			count++;
			pos = nl + 1;
		}
		return count;
	}

	function clearWorkerTimers() {
		if (debounceTimer !== null) {
			window.clearTimeout(debounceTimer);
			debounceTimer = null;
		}
		if (busyIndicatorTimer !== null) {
			window.clearTimeout(busyIndicatorTimer);
			busyIndicatorTimer = null;
		}
	}

	function clearCommitTimer() {
		if (commitTimer !== null) {
			window.clearTimeout(commitTimer);
			commitTimer = null;
		}
	}

	function determineWindowMode(fullLen: number, offsets: Int32Array, maxLineLen: number): BufferWindowMode {
		if (maxLineLen >= SINGLE_LINE_CHAR_THRESHOLD || (fullLen > DIRECT_EDITOR_MAX_BYTES && offsets.length <= 20)) {
			return 'char-window';
		}
		if (fullLen > DIRECT_EDITOR_MAX_BYTES || offsets.length > DIRECT_EDITOR_MAX_LINES) {
			return 'line-window';
		}
		return 'direct';
	}

	function syncTextareaDomValue(nextText: string, resetScroll: boolean) {
		if (!sourceEl) return;
		if (sourceEl.value !== nextText) {
			sourceEl.value = nextText;
		}
		if (resetScroll) {
			sourceEl.scrollTop = 0;
			scrollTopPx = 0;
		}
	}

	function loadWindowSlice(
		full: string,
		offsets: Int32Array,
		nextMode: BufferWindowMode,
		targetStartLine: number,
		targetStartChar: number,
		resetScroll: boolean
	) {
		windowMode = nextMode;
		loadedFullLength = full.length;
		totalBufferLines = offsets.length;
		windowDirty = false;
		clearCommitTimer();

		if (nextMode === 'direct') {
			slicePrefix = '';
			sliceJoiner = '';
			sliceSuffix = '';
			sliceText = full;
			loadedSliceLength = full.length;
			const lines = offsets.length;
			sliceLineCount = lines;
			loadedSliceLineCount = lines;
			windowStartLine = 0;
			windowStartChar = 0;
			charWindowStartLine = 1;
			syncTextareaDomValue(full, resetScroll);
			return;
		}

		if (nextMode === 'line-window') {
			const totalLines = offsets.length;
			const safeStart = Math.max(0, Math.min(targetStartLine, Math.max(0, totalLines - 1)));
			const endLine = Math.min(totalLines, safeStart + WINDOW_LINE_COUNT);
			const prefixEnd = offsets[safeStart];
			const rawSliceEnd = endLine < totalLines ? offsets[endLine] : full.length;
			let sliceEnd = rawSliceEnd;

			// Keep newline separator outside sliceText so editing last visible line never merges lines
			if (endLine < totalLines && sliceEnd > prefixEnd && full.charCodeAt(sliceEnd - 1) === 10) {
				sliceEnd--;
				if (sliceEnd > prefixEnd && full.charCodeAt(sliceEnd - 1) === 13) {
					sliceEnd--;
				}
			}

			const nextSlice = full.slice(prefixEnd, sliceEnd);
			slicePrefix = prefixEnd > 0 ? full.slice(0, prefixEnd) : '';
			sliceJoiner = full.slice(sliceEnd, rawSliceEnd);
			sliceSuffix = rawSliceEnd < full.length ? full.slice(rawSliceEnd) : '';
			sliceText = nextSlice;
			loadedSliceLength = nextSlice.length;
			const lines = countNewlineLines(nextSlice);
			sliceLineCount = lines;
			loadedSliceLineCount = lines;
			windowStartLine = safeStart;
			windowStartChar = prefixEnd;
			charWindowStartLine = safeStart + 1;
			syncTextareaDomValue(nextSlice, resetScroll);
			return;
		}

		// char-window mode for minified single/few-line payloads
		const totalLen = full.length;
		let safeStart = Math.max(0, Math.min(targetStartChar, Math.max(0, totalLen - 1)));
		if (safeStart > 0 && totalLen > 0) {
			const code = full.charCodeAt(safeStart);
			if (code >= 0xdc00 && code <= 0xdfff) safeStart--;
		}
		let rawEnd = Math.min(totalLen, safeStart + CHAR_WINDOW_SIZE);
		if (rawEnd < totalLen && rawEnd > safeStart) {
			const tailCode = full.charCodeAt(rawEnd - 1);
			if (tailCode >= 0xd800 && tailCode <= 0xdbff) rawEnd--;
		}

		const nextSlice = full.slice(safeStart, rawEnd);
		slicePrefix = safeStart > 0 ? full.slice(0, safeStart) : '';
		sliceJoiner = '';
		sliceSuffix = rawEnd < totalLen ? full.slice(rawEnd) : '';
		sliceText = nextSlice;
		loadedSliceLength = nextSlice.length;
		const lines = countNewlineLines(nextSlice);
		sliceLineCount = lines;
		loadedSliceLineCount = lines;
		windowStartChar = safeStart;
		charWindowStartLine = findLineIndexForOffset(offsets, safeStart) + 1;
		windowStartLine = charWindowStartLine - 1;
		syncTextareaDomValue(nextSlice, resetScroll);
	}

	function rebuildFromExternalBuffer(full: string) {
		const info = buildLineStartOffsets(full);
		lineOffsets = info.offsets;
		maxBufferLineLength = info.maxLineLength;
		const nextMode = determineWindowMode(full.length, info.offsets, info.maxLineLength);
		loadWindowSlice(full, info.offsets, nextMode, 0, 0, true);
	}

	/** Splices any un-flushed windowed edits into the full bound value. */
	export function flush(): string {
		clearCommitTimer();
		if (sourceEl && sourceEl.value !== sliceText) {
			sliceText = sourceEl.value;
			sliceLineCount = countNewlineLines(sliceText);
		}
		if (!windowDirty) return value;

		const nextFull =
			windowMode === 'direct'
				? sliceText
				: `${slicePrefix}${sliceText}${sliceJoiner}${sliceSuffix}`;
		windowDirty = false;

		const info = buildLineStartOffsets(nextFull);
		lineOffsets = info.offsets;
		totalBufferLines = info.offsets.length;
		maxBufferLineLength = info.maxLineLength;
		loadedFullLength = nextFull.length;
		loadedSliceLength = sliceText.length;
		loadedSliceLineCount = sliceLineCount;

		const nextMode = determineWindowMode(nextFull.length, info.offsets, info.maxLineLength);
		if (nextMode !== windowMode) {
			const approxCharOffset =
				windowMode === 'char-window'
					? windowStartChar
					: info.offsets[Math.min(windowStartLine, info.offsets.length - 1)] ?? 0;
			const targetLine = findLineIndexForOffset(info.offsets, approxCharOffset);
			loadWindowSlice(nextFull, info.offsets, nextMode, targetLine, approxCharOffset, false);
		}

		lastCommittedFullValue = nextFull;
		value = nextFull;
		return nextFull;
	}

	function scheduleWindowCommit(immediate = false) {
		clearCommitTimer();
		if (immediate) {
			flush();
			return;
		}
		commitTimer = window.setTimeout(() => {
			commitTimer = null;
			flush();
		}, WINDOW_COMMIT_DEBOUNCE_MS);
	}

	function navigateToLineWindow(targetStartLine: number) {
		const full = flush();
		const nextMode = determineWindowMode(full.length, lineOffsets, maxBufferLineLength);
		loadWindowSlice(full, lineOffsets, nextMode, targetStartLine, 0, true);
		cursorLine = windowBaseLine;
		cursorCol = 1;
	}

	function navigateToCharWindow(targetStartChar: number) {
		const full = flush();
		const nextMode = determineWindowMode(full.length, lineOffsets, maxBufferLineLength);
		loadWindowSlice(full, lineOffsets, nextMode, 0, targetStartChar, true);
		cursorLine = windowBaseLine;
		cursorCol = 1;
	}

	function stepWindow(direction: 'first' | 'prev' | 'next' | 'last') {
		if (windowMode === 'char-window') {
			const step = CHAR_WINDOW_SIZE;
			const target =
				direction === 'first'
					? 0
					: direction === 'last'
						? maxCharWindowStart
						: direction === 'prev'
							? Math.max(0, windowStartChar - step)
							: Math.min(maxCharWindowStart, windowStartChar + step);
			navigateToCharWindow(target);
			return;
		}
		const target =
			direction === 'first'
				? 0
				: direction === 'last'
					? maxLineWindowStart
					: direction === 'prev'
						? Math.max(0, windowStartLine - WINDOW_LINE_COUNT)
						: Math.min(maxLineWindowStart, windowStartLine + WINDOW_LINE_COUNT);
		navigateToLineWindow(target);
	}

	function handleJumpToLineSubmit(event?: SubmitEvent) {
		event?.preventDefault();
		const parsed = Number.parseInt(String(gotoLineInput ?? '').trim(), 10);
		if (!Number.isFinite(parsed) || parsed < 1) return;
		const clampedLineIdx = Math.min(Math.max(0, parsed - 1), Math.max(0, totalBufferLines - 1));
		navigateToLineWindow(clampedLineIdx);
	}

	export function jumpToLine(lineNum: number) {
		const target = Math.max(1, Math.min(Math.floor(lineNum), Math.max(1, totalBufferLines)));
		if (windowMode === 'line-window') {
			navigateToLineWindow(target - 1);
		} else {
			const approxOffset = lineOffsets[Math.min(target - 1, lineOffsets.length - 1)] ?? 0;
			if (windowMode === 'char-window') {
				navigateToCharWindow(approxOffset);
			} else if (sourceEl) {
				sourceEl.scrollTop = Math.max(0, (target - 1) * LINE_HEIGHT_PX);
				scrollTopPx = sourceEl.scrollTop;
				sourceEl.focus();
				sourceEl.setSelectionRange(approxOffset, approxOffset);
				scheduleCursorUpdate();
			}
		}
	}

	export async function reauditLinks(column: string, respectRejected: boolean) {
		activeLinkColumn = column;
		activeRespectRejected = respectRejected;
		const full = flush();
		const res = await workerClient.auditLinks({
			content: full,
			formatSelector,
			linkColumn: column,
			respectRejectedStatus: respectRejected
		});
		if (!res.stale && res.ok && res.linkAudit) {
			workerLinkAudit = res.linkAudit;
			emitSnapshot();
		}
	}

	export async function checkCandidateLink(
		candidate: string,
		column: string,
		respectRejected: boolean
	): Promise<CanonicalClaimMatch> {
		const full = flush();
		const res = await workerClient.checkCandidateLink({
			content: full,
			formatSelector,
			candidate,
			linkColumn: column,
			respectRejectedStatus: respectRejected
		});
		return res.match;
	}

	export async function deduplicateByLink() {
		await runTransformOp('dedup-links');
	}

	function emitSnapshot() {
		onSnapshotChange?.({
			formatInfo: workerFormatInfo,
			analysis: workerAnalysis,
			metrics: workerMetrics,
			sha256: workerSha256,
			isProcessing,
			linkAudit: workerLinkAudit ?? undefined
		});
	}

	function getAdaptiveDebounceMs(len: number, isInitialLoad: boolean): number {
		if (isInitialLoad) return 0;
		if (len <= 64 * 1024) return 40;
		if (len <= 1024 * 1024) return 150;
		if (len <= 8 * 1024 * 1024) return 280;
		return 380;
	}

	async function runWorkerProcess(
		snapshotValue: string,
		snapshotHint: FormatSelector,
		snapshotDark: boolean,
		renderPreview: boolean,
		rowOffset: number,
		pageSize: number
	) {
		const outcome = await workerClient.processBuffer({
			content: snapshotValue,
			formatSelector: snapshotHint,
			darkCanvas: snapshotDark,
			renderPreview,
			rowOffset,
			pageSize,
			computeHash: true,
			linkColumn: activeLinkColumn,
			respectRejectedStatus: activeRespectRejected
		});

		if (outcome.stale) return;

		if (busyIndicatorTimer !== null) {
			window.clearTimeout(busyIndicatorTimer);
			busyIndicatorTimer = null;
		}
		workerFormatInfo = outcome.formatInfo;
		workerAnalysis = outcome.analysis;
		workerMetrics = outcome.metrics;
		workerSha256 = outcome.sha256;
		workerLinkAudit = outcome.linkAudit;
		totalPreviewRows = outcome.totalPreviewRows;
		if (outcome.previewSrcDoc !== null) {
			previewSrcDoc = outcome.previewSrcDoc;
			lastRenderedPageKey = `${snapshotValue.length}:${snapshotHint}:${snapshotDark}:${rowOffset}:${pageSize}`;
		}
		isProcessing = false;
		showBusyBanner = false;
		emitSnapshot();
	}

	async function runPageRenderOnly(
		snapshotValue: string,
		snapshotHint: FormatSelector,
		snapshotDark: boolean,
		rowOffset: number,
		pageSize: number
	) {
		const pageKey = `${snapshotValue.length}:${snapshotHint}:${snapshotDark}:${rowOffset}:${pageSize}`;
		if (pageKey === lastRenderedPageKey && previewSrcDoc) return;

		const outcome = await workerClient.renderPage({
			content: snapshotValue,
			formatSelector: snapshotHint,
			darkCanvas: snapshotDark,
			rowOffset,
			pageSize
		});
		if (outcome.stale) return;
		if (outcome.ok && outcome.previewSrcDoc !== null) {
			previewSrcDoc = outcome.previewSrcDoc;
			totalPreviewRows = outcome.totalPreviewRows;
			lastRenderedPageKey = pageKey;
		} else {
			await runWorkerProcess(snapshotValue, snapshotHint, snapshotDark, true, rowOffset, pageSize);
		}
	}

	$effect(() => {
		if (theme !== lastThemeProp) {
			lastThemeProp = theme;
			canvasOverride = null;
		}
	});

	// Sync external buffer replacements into window engine and launch off-thread analysis
	$effect(() => {
		const currentValue = value;
		const currentHint = formatSelector;
		const currentSplit = untrack(() => mode === 'split');
		const currentDark = untrack(() => previewDark);

		if (currentValue !== lastWorkerBufferRef || currentHint !== lastProcessedHint) {
			const isInitialOrExternal =
				lastWorkerBufferRef === null || currentValue !== lastCommittedFullValue;

			if (currentValue !== lastCommittedFullValue) {
				lastCommittedFullValue = currentValue;
				untrack(() => rebuildFromExternalBuffer(currentValue));
			}

			const firstMount = lastWorkerBufferRef === null;
			lastWorkerBufferRef = currentValue;
			lastProcessedHint = currentHint;
			previewPage = 0;
			clearWorkerTimers();
			isProcessing = true;
			emitSnapshot();

			const delay = getAdaptiveDebounceMs(currentValue.length, firstMount || isInitialOrExternal);
			if (currentValue.length > 128 * 1024) {
				busyIndicatorTimer = window.setTimeout(() => {
					if (isProcessing) showBusyBanner = true;
				}, 120);
			} else {
				showBusyBanner = false;
			}

			debounceTimer = window.setTimeout(() => {
				debounceTimer = null;
				const offset = previewPage * previewPageSize;
				void runWorkerProcess(
					currentValue,
					currentHint,
					currentDark,
					currentSplit,
					offset,
					previewPageSize
				);
			}, delay);
		}
	});

	// Fast cached page/theme/split switch without re-parsing buffer
	$effect(() => {
		const currentSplit = mode === 'split';
		const currentDark = previewDark;
		const currentSize = previewPageSize;
		const currentPage = previewPage;
		const currentHint = formatSelector;
		const currentValue = untrack(() => value);
		if (!currentSplit || isProcessing) return;

		const safePages = Math.max(1, Math.ceil(totalPreviewRows / Math.max(1, currentSize)));
		const clampedPage = Math.min(currentPage, safePages - 1);
		const offset = Math.max(0, clampedPage) * currentSize;
		void runPageRenderOnly(currentValue, currentHint, currentDark, offset, currentSize);
	});

	onMount(() => {
		if (sourceEl) {
			syncTextareaDomValue(sliceText, false);
			viewportHeightPx = Math.min(Math.max(sourceEl.clientHeight || 440, 240), 700);
			resizeObserver = new ResizeObserver((entries) => {
				const h = entries[0]?.contentRect?.height;
				if (h && h > 0) {
					const bounded = Math.min(Math.max(h, 240), 700);
					if (Math.abs(bounded - viewportHeightPx) >= 2) {
						viewportHeightPx = bounded;
					}
				}
			});
			resizeObserver.observe(sourceEl);
		}
	});

	onDestroy(() => {
		clearWorkerTimers();
		clearCommitTimer();
		if (scrollRafId !== null) cancelAnimationFrame(scrollRafId);
		if (cursorRafId !== null) cancelAnimationFrame(cursorRafId);
		resizeObserver?.disconnect();
		workerClient.dispose();
	});

	async function switchMode(nextMode: EditorMode) {
		if (nextMode === mode) return;
		flush();
		mode = nextMode;
		await tick();
		syncTextareaDomValue(sliceText, false);
		sourceEl?.focus();
		scheduleCursorUpdate();
		emitLog('EDITOR', `Switched editor view to ${nextMode.toUpperCase()} mode`);
	}

	function handleSourceScroll() {
		if (scrollRafId !== null) return;
		scrollRafId = requestAnimationFrame(() => {
			scrollRafId = null;
			if (sourceEl) {
				scrollTopPx = sourceEl.scrollTop;
			}
		});
	}

	function scheduleCursorUpdate() {
		if (cursorRafId !== null) return;
		cursorRafId = requestAnimationFrame(() => {
			cursorRafId = null;
			if (!sourceEl) return;
			const pos = sourceEl.selectionStart ?? 0;
			const lc = computeCursorLineCol(sliceText, pos);
			cursorLine = windowBaseLine + lc.line - 1;
			cursorCol = lc.col;
		});
	}

	function handleSourceInput() {
		if (!sourceEl) return;
		sliceText = sourceEl.value;
		sliceLineCount = countNewlineLines(sliceText);
		windowDirty = true;
		scheduleCursorUpdate();
		// Direct mode commits on micro-coalesced tick (0ms) or direct update; windowed coalesces rapid keystrokes
		if (windowMode === 'direct') {
			scheduleWindowCommit(true);
		} else {
			scheduleWindowCommit(false);
		}
	}

	function handleSourceBlur() {
		flush();
	}

	async function handleSourceKeyDown(event: KeyboardEvent) {
		if (!sourceEl) return;

		if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') {
			event.preventDefault();
			flush();
			onSubmitToMedia?.();
			return;
		}
		if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's') {
			event.preventDefault();
			if (hasAnyContent) await handleDownload();
			return;
		}
		if ((event.ctrlKey || event.metaKey) && event.shiftKey && event.key.toLowerCase() === 'f') {
			event.preventDefault();
			await handleBeautify();
			return;
		}

		if (event.key === 'Tab') {
			event.preventDefault();
			const start = sourceEl.selectionStart;
			const end = sourceEl.selectionEnd;
			const current = sourceEl.value;

			let nextSlice = current;
			let nextSelStart = start;
			let nextSelEnd = end;

			if (event.shiftKey) {
				const lineStart = current.lastIndexOf('\n', start - 1) + 1;
				const selectedBlock = current.slice(lineStart, end);
				const outdented = selectedBlock.replace(/^ {1,2}/gm, '');
				const removed = selectedBlock.length - outdented.length;
				nextSlice = current.slice(0, lineStart) + outdented + current.slice(end);
				nextSelStart = Math.max(lineStart, start - (removed > 0 ? 2 : 0));
				nextSelEnd = Math.max(lineStart, end - removed);
			} else if (start !== end) {
				const lineStart = current.lastIndexOf('\n', start - 1) + 1;
				const selectedBlock = current.slice(lineStart, end);
				const indented = selectedBlock.replace(/^/gm, '  ');
				const added = indented.length - selectedBlock.length;
				nextSlice = current.slice(0, lineStart) + indented + current.slice(end);
				nextSelStart = start + 2;
				nextSelEnd = end + added;
			} else {
				nextSlice = current.slice(0, start) + '  ' + current.slice(end);
				nextSelStart = nextSelEnd = start + 2;
			}

			sliceText = nextSlice;
			sliceLineCount = countNewlineLines(nextSlice);
			windowDirty = true;
			syncTextareaDomValue(nextSlice, false);
			sourceEl.setSelectionRange(nextSelStart, nextSelEnd);
			scheduleCursorUpdate();
			scheduleWindowCommit(windowMode === 'direct');
		}
	}

	async function insertSnippet(openTag: string, closeTag = '', placeholder = '') {
		if (!sourceEl) {
			const full = flush();
			const updated = `${full}${openTag}${placeholder}${closeTag}`;
			value = updated;
			return;
		}
		const current = sourceEl.value;
		const start = sourceEl.selectionStart ?? current.length;
		const end = sourceEl.selectionEnd ?? current.length;
		const selected = current.slice(start, end);
		const inner = selected || placeholder;
		const inserted = `${openTag}${inner}${closeTag}`;

		const nextSlice = current.slice(0, start) + inserted + current.slice(end);
		sliceText = nextSlice;
		sliceLineCount = countNewlineLines(nextSlice);
		windowDirty = true;
		syncTextareaDomValue(nextSlice, false);
		sourceEl.focus();
		const caretStart = start + openTag.length;
		const caretEnd = caretStart + inner.length;
		sourceEl.setSelectionRange(caretStart, caretEnd);
		scheduleCursorUpdate();
		scheduleWindowCommit(windowMode === 'direct');
	}

	function applyPreset(presetId: string) {
		const preset = EDITOR_PRESETS.find((item) => item.id === presetId);
		if (!preset) return;
		clearCommitTimer();
		windowDirty = false;
		value = preset.content;
		formatSelector = preset.format;
		const msg = `Loaded "${preset.label}" (${formatBytes(preset.content.length)})`;
		emitLog('TEMPLATE', msg);
		notify('info', 'TEMPLATE LOADED', msg);
	}

	function selectFormatMode(next: FormatSelector) {
		flush();
		formatSelector = next;
		emitLog('FORMAT', `Format mode set to ${next.toUpperCase()}`);
	}

	async function runTransformOp(op: 'beautify' | 'minify' | 'convert' | 'dedup-links') {
		const full = flush();
		if (!hasNonWhitespace(full) || isTransforming) return;
		isTransforming = true;
		transformLabel =
			op === 'beautify'
				? 'Formatting buffer in background worker...'
				: op === 'minify'
					? 'Compacting buffer in background worker...'
					: op === 'dedup-links'
						? 'Removing duplicate canonical links (bentuk_catat) in background worker...'
						: `Converting to ${formatInfo.kind === 'json' ? 'CSV' : 'JSON'} in background worker...`;
		try {
			const res = await workerClient.transformBuffer({
				op,
				content: full,
				kind: formatInfo.kind,
				linkColumn: activeLinkColumn,
				respectRejectedStatus: activeRespectRejected
			});
			if (op === 'convert') {
				if (!res.ok) {
					notify('warning', 'CONVERSION SKIPPED', res.note);
					emitLog('WARN', res.note);
					return;
				}
				value = res.content;
				formatSelector = res.targetKind;
				emitLog('FORMAT', res.note);
				notify('success', `CONVERTED TO ${res.targetKind.toUpperCase()}`, res.note);
			} else if (op === 'dedup-links') {
				if (!res.ok) {
					notify('warning', 'DEDUP LINK SKIPPED', res.note);
					emitLog('WARN', res.note);
					return;
				}
				if (res.content !== full) {
					value = res.content;
				}
				emitLog('LINK_DEDUP', res.note);
				notify('success', 'LINK DEDUPLICATION', res.note);
			} else {
				value = res.content;
				emitLog('FORMAT', res.note);
				notify(
					res.ok ? 'info' : 'warning',
					op === 'beautify' ? 'FORMAT BUFFER' : 'COMPACT BUFFER',
					res.note
				);
			}
		} finally {
			isTransforming = false;
			transformLabel = '';
		}
	}

	async function handleBeautify() {
		await runTransformOp('beautify');
	}

	async function handleMinify() {
		await runTransformOp('minify');
	}

	async function handleConvertFormat() {
		await runTransformOp('convert');
	}

	async function handleCopy() {
		const full = flush();
		if (!full) return;
		try {
			await navigator.clipboard.writeText(full);
			copied = true;
			const msg = `Copied ${formatBytes(byteCount)} to clipboard`;
			emitLog('CLIPBOARD', msg);
			notify('success', 'COPIED TO CLIPBOARD', msg);
			setTimeout(() => {
				copied = false;
			}, 1800);
		} catch {
			const msg = 'Clipboard access blocked by browser permissions';
			emitLog('ERROR', msg);
			notify('error', 'CLIPBOARD BLOCKED', msg);
		}
	}

	async function handleDownload() {
		const full = flush();
		const ext = formatInfo.ext === 'csv' ? 'csv' : 'json';
		const downloadName = await generateHashedFilename(ext);
		const blob = new Blob([full], { type: formatInfo.mime || 'text/plain;charset=utf-8' });
		const url = URL.createObjectURL(blob);
		const anchor = document.createElement('a');
		anchor.href = url;
		anchor.download = downloadName;
		anchor.click();
		setTimeout(() => URL.revokeObjectURL(url), 1000);
		const msg = `Downloaded "${downloadName}" (${formatBytes(byteCount)})`;
		emitLog('EXPORT', msg);
		notify('success', 'FILE EXPORTED', msg);
	}

	function handleClear() {
		clearCommitTimer();
		windowDirty = false;
		value = '';
		cursorLine = 1;
		cursorCol = 1;
		scrollTopPx = 0;
		if (sourceEl) sourceEl.scrollTop = 0;
		emitLog('EDITOR', 'Cleared editor buffer');
		notify('warning', 'BUFFER CLEARED', 'Cleared all content from Text Editor.');
	}
</script>

<section class="cyber-panel editor-shell" aria-labelledby="editor-heading">
	<header class="cyber-panel-header editor-header">
		<div class="header-left">
			<div class="terminal-label" id="editor-heading">
				<CyberIcon name="code" size={16} />
				<span>CSV &amp; JSON Studio Editor</span>
			</div>
			{#if activeFilename}
				<span class="cyber-badge" title={`Editing loaded file: ${activeFilename}`}>
					{activeFilename}
				</span>
			{/if}
			<span
				class="cyber-badge"
				class:cyber-badge-csv={formatInfo.kind === 'csv'}
				class:cyber-badge-json={formatInfo.kind === 'json'}
			>
				{formatInfo.label}
			</span>
		</div>

		<div class="header-right-controls">
			<div class="seg-group" role="group" aria-label="Editor format mode">
				{#each FORMAT_OPTIONS as opt (opt.value)}
					<button
						type="button"
						class="seg-btn"
						class:active={formatSelector === opt.value}
						aria-pressed={formatSelector === opt.value}
						onclick={() => selectFormatMode(opt.value)}
						data-format-option={opt.value}
					>
						{opt.value === 'auto' ? 'Auto' : opt.value.toUpperCase()}
					</button>
				{/each}
			</div>

			<div class="mode-tabs" role="tablist" aria-label="Editor display mode">
				<button
					type="button"
					role="tab"
					aria-selected={mode === 'source'}
					class="mode-tab"
					class:active={mode === 'source'}
					onclick={() => switchMode('source')}
				>
					<CyberIcon name="code" size={14} />
					<span>Code</span>
				</button>
				<button
					type="button"
					role="tab"
					aria-selected={mode === 'split'}
					class="mode-tab"
					class:active={mode === 'split'}
					onclick={() => switchMode('split')}
				>
					<CyberIcon name="split" size={14} />
					<span>Split</span>
				</button>
			</div>
		</div>
	</header>

	<!-- Streamlined Toolbar: Snippets + Quick Templates + Format -->
	<div class="toolbar">
		<div class="toolbar-group" aria-label="Quick format snippets">
			<span class="tool-caption">Insert</span>
			{#each activeSnippets as snip (snip.label)}
				<button
					type="button"
					class="tool-btn"
					onclick={() => insertSnippet(snip.openTag, snip.closeTag, snip.placeholder)}
					title={snip.title}
				>
					{snip.label}
				</button>
			{/each}
		</div>

		<div class="toolbar-actions">
			<div class="preset-pills" role="group" aria-label="Quick templates">
				<span class="tool-caption">Templates</span>
				{#each EDITOR_PRESETS as preset (preset.id)}
					<button
						type="button"
						class="tool-btn preset-pill-btn"
						onclick={() => applyPreset(preset.id)}
						title={preset.description}
						data-preset-id={preset.id}
					>
						{preset.id === 'json-payload'
							? 'JSON Object'
							: preset.id === 'json-records'
								? 'JSON Array'
								: 'CSV Table'}
					</button>
				{/each}
			</div>

			<button
				type="button"
				class="cyber-btn btn-xs"
				onclick={handleBeautify}
				disabled={!hasAnyContent || isTransforming}
				title="Format / beautify buffer (Ctrl+Shift+F)"
			>
				Format
			</button>
			<button
				type="button"
				class="cyber-btn cyber-btn-ghost btn-xs"
				onclick={handleMinify}
				disabled={!hasAnyContent || isTransforming}
				title="Minify JSON or compact CSV"
			>
				<CyberIcon name="minimize" size={12} />
				<span>Minify</span>
			</button>
			<button
				type="button"
				class="cyber-btn cyber-btn-ghost btn-xs"
				onclick={handleConvertFormat}
				disabled={!hasAnyContent || !workerAnalysis.valid || isTransforming || isProcessing}
				title={formatInfo.kind === 'json'
					? 'Convert JSON records to CSV table'
					: 'Convert CSV rows to JSON array'}
			>
				<CyberIcon name="swap" size={12} />
				<span>To {formatInfo.kind === 'json' ? 'CSV' : 'JSON'}</span>
			</button>
		</div>
	</div>

	{#if isTransforming}
		<PreviewProgressBar
			mode="loading"
			indeterminate={true}
			title={transformLabel || 'Processing buffer in Web Worker...'}
			detail={`Size: ${formatBytes(byteCount)} — keeping editor responsive`}
		/>
	{:else if showBusyBanner}
		<PreviewProgressBar
			mode="loading"
			indeterminate={true}
			title="Analyzing large buffer & building paginated preview in background..."
			detail={`${formatBytes(byteCount)} — windowed editor stays responsive at <5ms keystroke latency`}
		/>
	{:else if hasHugeSingleLine}
		<PreviewProgressBar
			mode="partial"
			percent={100}
			title={`Large minified line detected (${formatBytes(Math.max(maxBufferLineLength, workerMetrics.maxLineLength))} on a single line)`}
			detail="Format into multi-line lines in background worker for instant line-window navigation."
			primaryActionLabel="Format in Worker"
			primaryActionDisabled={isTransforming}
			onPrimaryAction={handleBeautify}
		/>
	{/if}

	<!-- Main Editor Surface -->
	<div class="editor-stage" class:split-layout={mode === 'split'}>
		<div class="source-pane">
			<div class="pane-subheader">
				<span class="pane-title-truncate">
					Source Buffer ({formatInfo.ext.toUpperCase()})
					{#if windowMode !== 'direct'}
						<span class="window-mode-pill">WINDOWED</span>
					{/if}
				</span>
				<span class="cursor-pos mono">Ln {cursorLine}, Col {cursorCol}</span>
			</div>

			{#if windowMode !== 'direct'}
				<div class="source-window-bar mono" aria-label="Windowed buffer navigation">
					<div class="window-summary">
						{#if windowMode === 'line-window'}
							<span>Lines {windowStartLine + 1}–{windowEndLineDisplay} of {lineCount}</span>
						{:else}
							<span>Chars {windowStartChar + 1}–{charWindowEnd} of {loadedFullLength}</span>
						{/if}
					</div>

					<div class="window-nav-controls">
						{#if windowMode === 'line-window'}
							<input
								type="range"
								class="window-scrubber"
								aria-label="Scroll across full file line windows"
								min="0"
								max={maxLineWindowStart}
								step={Math.max(1, Math.floor(WINDOW_LINE_COUNT / 4))}
								value={windowStartLine}
								onchange={(e) => navigateToLineWindow(Number((e.currentTarget as HTMLInputElement).value))}
							/>
						{:else}
							<input
								type="range"
								class="window-scrubber"
								aria-label="Scroll across minified character slices"
								min="0"
								max={maxCharWindowStart}
								step={Math.max(1024, Math.floor(CHAR_WINDOW_SIZE / 2))}
								value={windowStartChar}
								onchange={(e) => navigateToCharWindow(Number((e.currentTarget as HTMLInputElement).value))}
							/>
						{/if}

						<button
							type="button"
							class="win-btn"
							onclick={() => stepWindow('first')}
							disabled={windowMode === 'line-window' ? windowStartLine <= 0 : windowStartChar <= 0}
							title="Jump to start of buffer"
						>
							Top
						</button>
						<button
							type="button"
							class="win-btn"
							onclick={() => stepWindow('prev')}
							disabled={windowMode === 'line-window' ? windowStartLine <= 0 : windowStartChar <= 0}
							title="Previous slice"
						>
							Prev
						</button>
						<button
							type="button"
							class="win-btn"
							onclick={() => stepWindow('next')}
							disabled={
								windowMode === 'line-window'
									? windowStartLine >= maxLineWindowStart
									: windowStartChar >= maxCharWindowStart
							}
							title="Next slice"
						>
							Next
						</button>
						<button
							type="button"
							class="win-btn"
							onclick={() => stepWindow('last')}
							disabled={
								windowMode === 'line-window'
									? windowStartLine >= maxLineWindowStart
									: windowStartChar >= maxCharWindowStart
							}
							title="Jump to end of buffer"
						>
							End
						</button>

						{#if windowMode === 'line-window'}
							<form class="goto-form" onsubmit={handleJumpToLineSubmit}>
								<input
									type="number"
									class="goto-input"
									min="1"
									max={Math.max(1, lineCount)}
									placeholder="Ln #"
									aria-label="Jump to line number"
									bind:value={gotoLineInput}
								/>
								<button type="submit" class="win-btn">Go</button>
							</form>
						{/if}
					</div>
				</div>
			{/if}

			<div class="code-frame">
				<div
					class="line-gutter mono"
					style={`width: ${gutterWidthPx}px`}
					aria-hidden="true"
				>
					<div
						class="line-gutter-window"
						style={`transform: translateY(${gutterOffsetPx}px)`}
					>
						{#each visibleLineNumbers as ln (ln)}
							<div class="line-num">{ln}</div>
						{/each}
					</div>
				</div>
				<textarea
					bind:this={sourceEl}
					class="code-textarea mono"
					spellcheck="false"
					autocapitalize="off"
					autocomplete="off"
					autocorrect="off"
					aria-label="CSV and JSON text editor"
					placeholder={SOURCE_PLACEHOLDER}
					onscroll={handleSourceScroll}
					onkeydown={handleSourceKeyDown}
					onkeyup={scheduleCursorUpdate}
					onclick={scheduleCursorUpdate}
					oninput={handleSourceInput}
					onblur={handleSourceBlur}
				></textarea>
			</div>
		</div>

		{#if mode === 'split'}
			<div class="preview-pane">
				<div class="pane-subheader">
					<span class="preview-title">
						<CyberIcon name="eye" size={13} />
						<span>{formatInfo.kind === 'csv' ? 'Table Preview' : 'Structured Preview'}</span>
					</span>
					<div class="preview-controls">
						<button
							type="button"
							class="mini-toggle"
							class:toggle-on={previewDark}
							onclick={() => (canvasOverride = !previewDark)}
							title="Toggle preview canvas background"
						>
							{previewDark ? 'Dark Canvas' : 'Light Canvas'}
						</button>
					</div>
				</div>
				<PreviewPaginationBar
					totalLoadedRows={totalPreviewRows}
					pageSize={previewPageSize}
					currentPage={previewPage}
					onChangePageSize={(nextSize) => {
						previewPageSize = nextSize;
						previewPage = 0;
					}}
					onChangePage={(nextPage) => {
						previewPage = nextPage;
					}}
				/>
				<iframe
					title="Sandboxed CSV and JSON Live Preview"
					class="preview-frame"
					sandbox=""
					srcdoc={previewSrcDoc}
				></iframe>
			</div>
		{/if}
	</div>

	{#if !isProcessing && !windowDirty && !workerAnalysis.valid && hasAnyContent && workerAnalysis.error}
		<div class="inline-validation" role="alert">
			<CyberIcon name="alert" size={14} />
			<span>{workerAnalysis.error}</span>
		</div>
	{/if}

	<!-- Bottom Metrics & Utility Footer -->
	<footer class="editor-footer">
		<div class="metrics mono">
			<span>{lineCount}L · {wordCount}W · {formatBytes(byteCount)}</span>
			<span
				class="tag-summary"
				class:tag-error={!isProcessing && !windowDirty && !workerAnalysis.valid && hasAnyContent}
			>
				{#if (isProcessing || windowDirty) && hasAnyContent}
					Analyzing...
				{:else}
					{workerAnalysis.formatLabel} · {workerAnalysis.recordCount} rec · {workerAnalysis.fieldCount} fields
				{/if}
			</span>
		</div>

		<div class="footer-actions">
			<button type="button" class="cyber-btn btn-xs" onclick={handleCopy} disabled={!hasAnyBytes}>
				<CyberIcon name={copied ? 'check' : 'copy'} size={13} />
				<span>{copied ? 'Copied' : 'Copy'}</span>
			</button>
			<button type="button" class="cyber-btn btn-xs" onclick={handleDownload} disabled={!hasAnyBytes}>
				<CyberIcon name="download" size={13} />
				<span>Export .{formatInfo.ext}</span>
			</button>
			<button type="button" class="cyber-btn cyber-btn-danger btn-xs" onclick={handleClear} disabled={!hasAnyBytes}>
				<CyberIcon name="trash" size={13} />
				<span>Clear</span>
			</button>
		</div>
	</footer>
</section>

<style>
	.editor-shell {
		display: flex;
		flex-direction: column;
	}

	.editor-header {
		flex-wrap: wrap;
	}

	.header-left,
	.header-right-controls {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.seg-group,
	.mode-tabs {
		display: inline-flex;
		padding: 3px;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-dim);
		gap: 2px;
	}

	.seg-btn,
	.mode-tab {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		padding: 0.28rem 0.65rem;
		font-family: var(--font-sans);
		font-size: 0.74rem;
		font-weight: 600;
		color: var(--text-secondary);
		background: transparent;
		border: 1px solid transparent;
		border-radius: 6px;
		cursor: pointer;
		transition: all 140ms ease;
	}

	.seg-btn:hover,
	.mode-tab:hover {
		color: var(--text-heading);
		background: var(--bg-hover);
	}

	.seg-btn.active,
	.mode-tab.active {
		color: #ffffff;
		background: linear-gradient(135deg, #0284c7, #2563eb);
		box-shadow: 0 2px 8px rgba(37, 99, 235, 0.24);
	}

	.toolbar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.5rem 0.8rem;
		padding: 0.5rem 0.95rem;
		background: var(--bg-toolbar);
		border-bottom: 1px solid var(--border-dim);
	}

	.toolbar-group,
	.toolbar-actions,
	.preset-pills {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.32rem;
	}

	.tool-caption {
		font-size: 0.7rem;
		font-weight: 600;
		color: var(--text-muted);
		margin-right: 0.15rem;
	}

	.tool-btn {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		height: 27px;
		min-width: 28px;
		padding: 0 0.52rem;
		border-radius: 6px;
		border: 1px solid var(--border-dim);
		background: var(--btn-bg);
		color: var(--text-secondary);
		font-family: var(--font-mono);
		font-size: 0.7rem;
		font-weight: 600;
		cursor: pointer;
		transition: all 120ms ease;
	}

	.preset-pill-btn {
		font-family: var(--font-sans);
		font-size: 0.73rem;
	}

	.tool-btn:hover {
		border-color: var(--cyber-sky);
		color: var(--text-heading);
		background: var(--btn-hover-bg);
	}

	.btn-xs {
		padding: 0.3rem 0.65rem;
		font-size: 0.74rem;
	}

	.editor-stage {
		display: grid;
		grid-template-columns: 1fr;
		align-items: start;
	}

	.editor-stage.split-layout {
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
	}

	.source-pane,
	.preview-pane {
		display: flex;
		flex-direction: column;
		min-width: 0;
		overflow: hidden;
		contain: layout style;
	}

	.split-layout .source-pane {
		border-right: 1px solid var(--border-dim);
	}

	.pane-subheader {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
		min-height: 34px;
		padding: 0.35rem 0.85rem;
		font-size: 0.72rem;
		font-weight: 600;
		color: var(--text-secondary);
		background: var(--bg-subheader);
		border-bottom: 1px solid var(--border-subtle);
	}

	.pane-title-truncate {
		display: inline-flex;
		align-items: center;
		gap: 0.45rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		min-width: 0;
	}

	.window-mode-pill {
		padding: 0.08rem 0.38rem;
		border-radius: 999px;
		font-size: 0.62rem;
		font-weight: 700;
		letter-spacing: 0.04em;
		color: var(--cyber-cyan);
		background: rgba(14, 165, 233, 0.14);
		border: 1px solid rgba(56, 189, 248, 0.35);
	}

	.source-window-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.35rem 0.6rem;
		padding: 0.3rem 0.75rem;
		background: var(--bg-subpanel);
		border-bottom: 1px solid var(--border-subtle);
		font-size: 0.68rem;
		color: var(--text-secondary);
	}

	.window-summary {
		font-weight: 600;
		white-space: nowrap;
	}

	.window-nav-controls {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.28rem;
	}

	.window-scrubber {
		width: 96px;
		accent-color: var(--cyber-sky);
		cursor: pointer;
	}

	.win-btn {
		padding: 0.14rem 0.44rem;
		border-radius: 5px;
		border: 1px solid var(--border-dim);
		background: var(--btn-bg);
		color: var(--text-secondary);
		font-family: var(--font-mono);
		font-size: 0.66rem;
		font-weight: 600;
		cursor: pointer;
	}

	.win-btn:hover:not(:disabled) {
		border-color: var(--cyber-sky);
		color: var(--text-heading);
	}

	.win-btn:disabled {
		opacity: 0.42;
		cursor: not-allowed;
	}

	.goto-form {
		display: inline-flex;
		align-items: center;
		gap: 0.22rem;
	}

	.goto-input {
		width: 64px;
		padding: 0.12rem 0.32rem;
		border-radius: 5px;
		border: 1px solid var(--border-dim);
		background: var(--bg-input);
		color: var(--text-primary);
		font-family: var(--font-mono);
		font-size: 0.66rem;
	}

	.cursor-pos {
		white-space: nowrap;
		flex-shrink: 0;
		font-size: 0.68rem;
		color: var(--text-muted);
	}

	.preview-title {
		display: inline-flex;
		align-items: center;
		gap: 0.38rem;
		color: var(--text-primary);
		white-space: nowrap;
	}

	.preview-controls {
		display: flex;
		align-items: center;
		gap: 0.35rem;
	}

	.mini-toggle {
		padding: 0.16rem 0.5rem;
		border-radius: 6px;
		border: 1px solid var(--border-dim);
		background: var(--btn-bg);
		color: var(--text-secondary);
		font-size: 0.68rem;
		font-weight: 600;
		cursor: pointer;
		white-space: nowrap;
	}

	.mini-toggle.toggle-on {
		border-color: var(--cyber-sky);
		color: var(--cyber-cyan);
	}

	.code-frame {
		position: relative;
		flex: 0 0 auto;
		display: flex;
		height: clamp(340px, 50vh, 500px);
		max-height: clamp(340px, 50vh, 500px);
		background: var(--bg-input);
		overflow: hidden;
		contain: strict;
	}

	.line-gutter {
		position: relative;
		flex: 0 0 auto;
		height: 100%;
		overflow: hidden;
		user-select: none;
		text-align: right;
		font-size: 0.8rem;
		line-height: 21px;
		color: var(--text-muted);
		background: var(--bg-gutter);
		border-right: 1px solid var(--border-subtle);
	}

	.line-gutter-window {
		position: absolute;
		top: 12px;
		left: 7px;
		right: 7px;
		will-change: transform;
	}

	.line-num {
		height: 21px;
		line-height: 21px;
	}

	.code-textarea {
		flex: 1 1 auto;
		width: 100%;
		height: 100%;
		resize: none;
		border: none;
		outline: none;
		padding: 12px 14px;
		background: transparent;
		color: var(--text-primary);
		font-size: 0.8rem;
		line-height: 21px;
		tab-size: 2;
		white-space: pre;
		overflow: auto;
	}

	.code-textarea::placeholder {
		color: var(--text-muted);
		white-space: pre-wrap;
	}

	.preview-frame {
		flex: 0 0 auto;
		width: 100%;
		height: clamp(340px, 50vh, 500px);
		max-height: clamp(340px, 50vh, 500px);
		border: none;
		background: var(--bg-input);
	}

	.inline-validation {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		padding: 0.48rem 0.95rem;
		background: var(--btn-danger-bg);
		border-top: 1px solid var(--btn-danger-border);
		color: var(--status-danger);
		font-size: 0.76rem;
		font-weight: 600;
	}

	.editor-footer {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.55rem;
		padding: 0.55rem 0.95rem;
		background: var(--bg-subheader);
		border-top: 1px solid var(--border-dim);
		border-bottom-left-radius: var(--radius-lg);
		border-bottom-right-radius: var(--radius-lg);
	}

	.metrics {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.45rem 0.9rem;
		font-size: 0.71rem;
		color: var(--text-muted);
	}

	.tag-summary {
		color: var(--status-ok);
		font-weight: 600;
	}

	.tag-summary.tag-error {
		color: var(--status-danger);
	}

	.footer-actions {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	@media (max-width: 960px) {
		.editor-stage.split-layout {
			grid-template-columns: 1fr;
		}
		.split-layout .source-pane {
			border-right: none;
			border-bottom: 1px solid var(--border-dim);
		}
		.code-frame,
		.preview-frame {
			height: 320px;
			max-height: 320px;
		}
	}

	@media (max-width: 640px) {
		.header-right-controls {
			width: 100%;
			justify-content: space-between;
		}
		.editor-footer {
			flex-direction: column;
			align-items: flex-start;
		}
	}
</style>
