<script lang="ts">
	import { getContext, onDestroy, onMount } from 'svelte';
	import { page } from '$app/state';
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import PreviewProgressBar from '#lib/components/PreviewProgressBar.svelte';
	import type { ToastLevel } from '#lib/components/CyberToastStack.svelte';
	import {
		fetchMediaFilePreviewWithProgress,
		fetchMediaList,
		formatBytes,
		parsePreviewDataset,
		type MediaEntryInfo,
		type PreviewLoadProgress
	} from '#lib/utils/attackHelpers.ts';
	import {
		CLAIMS_JSON_MAX_BYTES,
		CLAIMS_MAX_ITEMS,
		DEFAULT_AI_USED_STRING,
		DEFAULT_NETRA_BASE_URL,
		DEFAULT_NETRA_MODEL,
		HACKATHON_303_ITEMS,
		MAX_UPDATES_PER_SEED,
		SUBMIT_COOLDOWN_SECONDS,
		buildSelectableDossierPdf,
		extractUniquePlaybookCandidates,
		inspectDossierPdf,
		validateHackathonClaimsJson,
		type DossierPdfInspection,
		type DossierPdfPageInput,
		type HackathonClaimEntry,
		type UniqueSeedCandidate
	} from '#lib/utils/hackathonPlaybook.ts';

	interface RecordedSubmissionEntry {
		id: string;
		seedDomain: string;
		registeredApex: string;
		submittedAt: string;
		updateNumber: number; // 0 = initial submit, 1..5 = update #1..5
		score: number;
		claimsCount: number;
	}

	const toastCtx = getContext<{
		push: (input: { level?: ToastLevel; title: string; message: string; durationMs?: number }) => void;
	} | undefined>('jutak-toast');

	function notify(level: ToastLevel, title: string, message: string, durationMs = 4200) {
		toastCtx?.push({ level, title, message, durationMs });
	}

	const STORAGE_KEY_COOLDOWN = 'jutak_h303_cooldown_until';
	const STORAGE_KEY_SUBMISSIONS = 'jutak_h303_submissions';
	const STORAGE_KEY_TEAM = 'jutak_h303_team';

	const PLAYBOOK_STEPS = [
		{ id: 'step-1', num: 1, title: 'Daftar & Bentuk Tim', route: '/hackaton-anti-judol/daftar' },
		{ id: 'step-2', num: 2, title: 'Ambil API Key Netra (DeepSeek)', route: '/hackaton-anti-judol/tim' },
		{ id: 'step-3', num: 3, title: 'Saring Link & Domain Unik (Merge)', route: '/preprocessing?mode=merge' },
		{ id: 'step-4', num: 4, title: 'Siapkan claims.json', route: 'Maks 64 KB · 40 item' },
		{ id: 'step-5', num: 5, title: 'Dossier PDF Teks Terpilih', route: 'Maks 25 MB · Non-Scan' },
		{ id: 'step-6', num: 6, title: 'Preview & Kotak Diabaikan', route: '/hackaton-anti-judol/submit' },
		{ id: 'step-7', num: 7, title: 'Jeda 5 Menit & Update (Maks 5x)', route: '/tim & /papan' }
	];

	// Step 1 & 2 Team + API Helper State
	let teamName = $state('Tim Garuda');
	let teamCode = $state('');
	let curlCopied = $state(false);
	let baseUrlCopied = $state(false);

	// Step 3: Merged Dataset -> Unique Non-Duplicate Link/Domain Extraction
	let mediaEntries = $state<MediaEntryInfo[]>([]);
	let loadingMedia = $state(false);
	let selectedMediaPath = $state('');
	let loadingFileProgress = $state<PreviewLoadProgress | null>(null);
	let loadFileError = $state<string | null>(null);
	let loadedRawText = $state('');
	let loadedFormatKind = $state<'csv' | 'json'>('csv');
	let pastedDatasetText = $state('');
	let sourceMode = $state<'media' | 'paste'>('media');

	let groupDomainFarm = $state(true);
	let excludeRuleInvalid = $state(false);
	let filterCandidateQuery = $state('');
	let candidatePage = $state(0);
	const CANDIDATES_PER_PAGE = 25;

	let parsedSourceDataset = $derived.by(() => {
		const txt = sourceMode === 'paste' ? pastedDatasetText : loadedRawText;
		if (!txt.trim()) return null;
		return parsePreviewDataset(txt, sourceMode === 'paste' ? 'auto' : loadedFormatKind, false);
	});

	let extraction = $derived.by(() => {
		if (!parsedSourceDataset) return null;
		return extractUniquePlaybookCandidates(parsedSourceDataset, {
			groupDomainFarm,
			excludeRuleInvalid,
			maxCandidates: 1_000_000
		});
	});

	let filteredCandidates = $derived.by(() => {
		const list = extraction?.candidates ?? [];
		const q = filterCandidateQuery.trim().toLowerCase();
		if (!q) return list;
		return list.filter(
			(c) =>
				c.canonical.toLowerCase().includes(q) ||
				c.registeredApex.toLowerCase().includes(q) ||
				c.rawLink.toLowerCase().includes(q) ||
				c.evidenceSummary.toLowerCase().includes(q)
		);
	});

	let totalCandidatePages = $derived(
		Math.max(1, Math.ceil(filteredCandidates.length / CANDIDATES_PER_PAGE))
	);
	let safeCandidatePage = $derived(Math.min(candidatePage, totalCandidatePages - 1));
	let visibleCandidates = $derived(
		filteredCandidates.slice(
			safeCandidatePage * CANDIDATES_PER_PAGE,
			(safeCandidatePage + 1) * CANDIDATES_PER_PAGE
		)
	);

	// Step 4 & 5: Interactive claims.json Builder + Dossier PDF Inspector/Generator
	let seedDomain = $state('contoh-slot123.xyz');
	let categoryClaim = $state('judol');
	let foundAt = $state(formatIsoWithWibOffset());
	let clusterText = $state('slot123-login.com\nslot123-rtp.net');
	let toolsText = $state('curl, crt.sh, urlscan.io');
	let aiUsedText = $state(DEFAULT_AI_USED_STRING);
	let contactEmail = $state('ketua@example.com');
	let actTicketRefId = $state('HS-2291-XYZ');
	let customEvidenceNotes = $state<Record<string, string>>({});

	let selectedClaimMap = $state<Record<string, { enabled: boolean; page: number }>>({
		EVID_BASIC: { enabled: true, page: 2 },
		LINK_ALT: { enabled: true, page: 3 },
		PAY_BANK: { enabled: true, page: 4 },
		ACT_TICKET: { enabled: true, page: 5 }
	});

	let claimsEditorMode = $state<'builder' | 'raw'>('builder');
	let rawClaimsJson = $state('');
	let pdfInspection = $state<DossierPdfInspection | null>(null);
	let pdfInspectBusy = $state(false);

	// Step 7: 5-Minute Cooldown & Submission/Update Tracker
	let cooldownUntilMs = $state(0);
	let remainingCooldownSec = $state(0);
	let submissionHistory = $state<RecordedSubmissionEntry[]>([]);
	let cooldownTimerHandle: number | null = null;

	function formatIsoWithWibOffset(date = new Date()): string {
		const wibMs = date.getTime() + 7 * 60 * 60 * 1000;
		const d = new Date(wibMs);
		const pad = (n: number) => String(n).padStart(2, '0');
		return `${d.getUTCFullYear()}-${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())}T${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}:${pad(d.getUTCSeconds())}+07:00`;
	}

	let generatedClaimsObject = $derived.by(() => {
		const claims: HackathonClaimEntry[] = [];
		for (const item of HACKATHON_303_ITEMS) {
			const cfg = selectedClaimMap[item.code];
			if (!cfg?.enabled) continue;
			const entry: HackathonClaimEntry = {
				item_code: item.code,
				evidence_page: Math.max(1, Math.floor(Number(cfg.page) || 1))
			};
			if (item.requiresRefId) {
				entry.ref_id = actTicketRefId.trim();
			}
			claims.push(entry);
		}
		const clusters = clusterText
			.split(/[\n,]+/)
			.map((s) => s.trim())
			.filter(Boolean);
		const tools = toolsText
			.split(/[\n,]+/)
			.map((s) => s.trim())
			.filter(Boolean);
		const aiList = aiUsedText
			.split('\n')
			.map((s) => s.trim())
			.filter(Boolean);

		return {
			seed_domain: seedDomain.trim(),
			category_claim: categoryClaim.trim() || 'judol',
			found_at: foundAt.trim(),
			claims,
			cluster_claim: clusters,
			tools_used: tools,
			ai_used: aiList,
			...(contactEmail.trim() ? { contact: contactEmail.trim() } : {})
		};
	});

	let activeClaimsJsonText = $derived(
		claimsEditorMode === 'raw'
			? rawClaimsJson
			: JSON.stringify(generatedClaimsObject, null, 2)
	);

	let claimsReport = $derived(validateHackathonClaimsJson(activeClaimsJsonText, pdfInspection));

	// Keep rawClaimsJson synced when switching into raw mode or initially
	function switchClaimsMode(next: 'builder' | 'raw') {
		if (next === claimsEditorMode) return;
		if (next === 'raw') {
			rawClaimsJson = JSON.stringify(generatedClaimsObject, null, 2);
		}
		claimsEditorMode = next;
	}

	let seedUpdateCounts = $derived.by(() => {
		const map = new Map<string, number>();
		for (const entry of submissionHistory) {
			map.set(entry.seedDomain, (map.get(entry.seedDomain) ?? 0) + 1);
		}
		return map;
	});

	let currentSeedSubmitCount = $derived(seedUpdateCounts.get(claimsReport.seedDomain) ?? 0);
	let currentSeedUpdatesUsed = $derived(Math.max(0, currentSeedSubmitCount - 1));
	let currentSeedIsUpdate = $derived(currentSeedSubmitCount > 0);
	let currentSeedOverUpdateLimit = $derived(currentSeedUpdatesUsed >= MAX_UPDATES_PER_SEED);
	let distinctOperatorCount = $derived(
		new Set(submissionHistory.map((e) => e.registeredApex).filter(Boolean)).size
	);
	let totalSubmissionCount = $derived(submissionHistory.length);

	function tickCooldown() {
		const diff = Math.max(0, Math.ceil((cooldownUntilMs - Date.now()) / 1000));
		remainingCooldownSec = diff;
	}

	function startCooldownTimer() {
		const until = Date.now() + SUBMIT_COOLDOWN_SECONDS * 1000;
		cooldownUntilMs = until;
		tickCooldown();
		try {
			localStorage.setItem(STORAGE_KEY_COOLDOWN, String(until));
		} catch {}
		notify('info', 'JEDA 5 MENIT AKTIF', 'Form terkunci 05:00 sesuai aturan Hackathon 303.');
	}

	function resetCooldownTimer() {
		cooldownUntilMs = 0;
		remainingCooldownSec = 0;
		try {
			localStorage.removeItem(STORAGE_KEY_COOLDOWN);
		} catch {}
	}

	function formatCountdown(sec: number): string {
		const m = Math.floor(sec / 60);
		const s = sec % 60;
		return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
	}

	function recordSubmittedEntry() {
		if (!claimsReport.hasValidSeedDomain) {
			notify('error', 'SEED DOMAIN TIDAK VALID', 'Perbaiki seed_domain sebelum mencatat submit.');
			return;
		}
		if (currentSeedIsUpdate && currentSeedOverUpdateLimit) {
			notify('warning', 'BATAS UPDATE TERCAPAI', `${claimsReport.seedDomain} sudah mencapai maksimal 5 update.`);
			return;
		}
		const entry: RecordedSubmissionEntry = {
			id: `sub-${Date.now()}`,
			seedDomain: claimsReport.seedDomain,
			registeredApex: claimsReport.registeredApex,
			submittedAt: formatIsoWithWibOffset(),
			updateNumber: currentSeedSubmitCount,
			score: claimsReport.effectiveClusterPoints,
			claimsCount: claimsReport.acceptedClaims.length
		};
		submissionHistory = [entry, ...submissionHistory];
		try {
			localStorage.setItem(STORAGE_KEY_SUBMISSIONS, JSON.stringify(submissionHistory));
		} catch {}
		startCooldownTimer();
	}

	function clearSubmissionHistory() {
		submissionHistory = [];
		try {
			localStorage.removeItem(STORAGE_KEY_SUBMISSIONS);
		} catch {}
		notify('info', 'RIWAYAT DIHAPUS', 'Riwayat tracker submit lokal dikosongkan.');
	}

	function saveTeamMeta() {
		try {
			localStorage.setItem(STORAGE_KEY_TEAM, JSON.stringify({ teamName, teamCode }));
		} catch {}
	}

	onMount(async () => {
		try {
			const savedTeam = localStorage.getItem(STORAGE_KEY_TEAM);
			if (savedTeam) {
				const t = JSON.parse(savedTeam) as { teamName?: string; teamCode?: string };
				if (t.teamName) teamName = t.teamName;
				if (t.teamCode) teamCode = t.teamCode;
			}
			const savedUntil = Number(localStorage.getItem(STORAGE_KEY_COOLDOWN) || 0);
			if (savedUntil > Date.now()) {
				cooldownUntilMs = savedUntil;
			}
			const savedSubs = localStorage.getItem(STORAGE_KEY_SUBMISSIONS);
			if (savedSubs) {
				const arr = JSON.parse(savedSubs);
				if (Array.isArray(arr)) submissionHistory = arr;
			}
		} catch {}

		tickCooldown();
		cooldownTimerHandle = window.setInterval(tickCooldown, 1000);

		const mediaParam = page.url.searchParams.get('media') || '';
		await refreshServerFiles(mediaParam);
	});

	onDestroy(() => {
		if (cooldownTimerHandle !== null) {
			window.clearInterval(cooldownTimerHandle);
			cooldownTimerHandle = null;
		}
	});

	async function refreshServerFiles(preferredPath = '') {
		loadingMedia = true;
		try {
			const inv = await fetchMediaList({ limit: 1000 });
			// Prioritize merged outputs first, then source CSV/JSON datasets
			const sorted = [...inv.entries].sort((a, b) => {
				if (a.category === 'merged' && b.category !== 'merged') return -1;
				if (b.category === 'merged' && a.category !== 'merged') return 1;
				return b.modified_ms - a.modified_ms;
			});
			mediaEntries = sorted;
			const target =
				(preferredPath && sorted.find((e) => e.relative_path === preferredPath)?.relative_path) ||
				sorted[0]?.relative_path ||
				'';
			if (target) {
				selectedMediaPath = target;
				await loadSelectedMediaDataset(target);
			}
		} catch {
			// Offline or no server media yet
		} finally {
			loadingMedia = false;
		}
	}

	async function loadSelectedMediaDataset(relPath: string) {
		if (!relPath) return;
		const meta = mediaEntries.find((e) => e.relative_path === relPath);
		loadFileError = null;
		loadingFileProgress = {
			loadedBytes: 0,
			totalBytes: meta?.size || 1024 * 1024,
			percent: 5,
			phase: 'downloading'
		};
		try {
			const res = await fetchMediaFilePreviewWithProgress(relPath, 32 * 1024 * 1024, {
				expectedBytes: meta?.size,
				onProgress: (p) => (loadingFileProgress = p)
			});
			loadedFormatKind = res.file_type === 'csv' ? 'csv' : 'json';
			loadedRawText = res.content;
			candidatePage = 0;
		} catch (err) {
			loadFileError = err instanceof Error ? err.message : 'Gagal memuat file merge';
		} finally {
			loadingFileProgress = null;
		}
	}

	function applyUniqueCandidateToBuilder(cand: UniqueSeedCandidate) {
		const cleanSeedHost = cand.canonical.split('/')[0] || cand.canonical;
		seedDomain = cleanSeedHost;
		categoryClaim = cand.category || 'judol';
		foundAt = formatIsoWithWibOffset();
		clusterText = cand.suggestedClusters.join('\n');

		const nextMap: Record<string, { enabled: boolean; page: number }> = {};
		let pageCursor = 2;
		for (const item of HACKATHON_303_ITEMS) {
			const enable = cand.suggestedClaims.includes(item.code);
			nextMap[item.code] = {
				enabled: enable,
				page: enable ? pageCursor++ : item.defaultPage
			};
		}
		selectedClaimMap = nextMap;
		if (cand.evidenceSummary) {
			customEvidenceNotes = {
				...customEvidenceNotes,
				EVID_BASIC: `URL sumber: ${cand.rawLink} | Bentuk catat: ${cand.canonical} | Ringkasan bukti: ${cand.evidenceSummary}`
			};
		}
		claimsEditorMode = 'builder';
		notify(
			'success',
			'KANDIDAT DIMUAT KE BUILDER',
			`Seed "${cleanSeedHost}" (${cand.suggestedClaims.length} item) siap diverifikasi & diekspor.`
		);
		document.getElementById('step-4')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
	}

	function toggleClaimItem(code: string) {
		const cur = selectedClaimMap[code];
		const spec = HACKATHON_303_ITEMS.find((x) => x.code === code);
		selectedClaimMap = {
			...selectedClaimMap,
			[code]: {
				enabled: !(cur?.enabled ?? false),
				page: cur?.page ?? spec?.defaultPage ?? 2
			}
		};
	}

	function setClaimPage(code: string, pageNum: number) {
		const cur = selectedClaimMap[code];
		selectedClaimMap = {
			...selectedClaimMap,
			[code]: {
				enabled: cur?.enabled ?? true,
				page: Math.max(1, Math.floor(pageNum || 1))
			}
		};
	}

	function syncPagesAndBuildDossierPages(): DossierPdfPageInput[] {
		const pages: DossierPdfPageInput[] = [
			{
				pageNumber: 1,
				title: `Ringkasan Dossier - ${seedDomain.trim() || 'seed-domain'}`,
				subtitle: `Kategori: ${categoryClaim} | Waktu temuan: ${foundAt} | AI: ${aiUsedText}`,
				lines: [
					`Seed Domain: ${seedDomain.trim()}`,
					`Registered Root Domain: ${claimsReport.registeredApex || '-'}`,
					`Cluster Mirrors: ${clusterText.split(/[\n,]+/).filter(Boolean).join(', ') || '(belum diisi)'}`,
					`Tools Used: ${toolsText}`,
					`AI Used: ${aiUsedText}`,
					'---',
					'Dokumen ini dihasilkan dalam format teks terseleksi (non-scan).',
					'Setiap halaman berikutnya memetakan tepat 1 topik bukti sesuai claims.json.'
				]
			}
		];

		const nextMap = { ...selectedClaimMap };
		for (const item of HACKATHON_303_ITEMS) {
			const cur = nextMap[item.code];
			if (!cur?.enabled) continue;
			const pageNum = pages.length + 1;
			nextMap[item.code] = { enabled: true, page: pageNum };
			const note = customEvidenceNotes[item.code]?.trim();
			const lines = [
				`Item Code: ${item.code} (${item.points} poin, kelas ${item.evalClass})`,
				`Target Seed Domain: ${seedDomain.trim()}`,
				`Deskripsi Aturan: ${item.description}`,
				item.requiresRefId ? `Nomor Tiket (ref_id): ${actTicketRefId.trim() || '(ISI REF_ID)'}` : '',
				`Waktu Cek: ${foundAt}`,
				'--- Bukti Teks Terstruktur ---',
				note || item.evidenceChecklist,
				clusterText.trim() && item.category === 'mirror'
					? `Domain Klaster / Mirror: ${clusterText.split(/[\n,]+/).filter(Boolean).join(', ')}`
					: ''
			].filter(Boolean);

			pages.push({
				pageNumber: pageNum,
				title: `${item.code} - ${seedDomain.trim()}`,
				subtitle: `Halaman fisik ${pageNum} untuk klaim ${item.code}`,
				lines
			});
		}

		selectedClaimMap = nextMap;
		claimsEditorMode = 'builder';
		return pages;
	}

	async function handleGenerateAndDownloadPdf() {
		const pages = syncPagesAndBuildDossierPages();
		const pdfBytes = buildSelectableDossierPdf(pages);
		const safeName = (seedDomain.trim() || 'submission').replace(/[^a-z0-9.-]/gi, '_');
		pdfInspection = await inspectDossierPdf(pdfBytes, `${safeName}-dossier.pdf`);

		const blob = new Blob([new Uint8Array(pdfBytes)], { type: 'application/pdf' });
		const url = URL.createObjectURL(blob);
		const a = document.createElement('a');
		a.href = url;
		a.download = `${safeName}-dossier.pdf`;
		a.click();
		setTimeout(() => URL.revokeObjectURL(url), 1000);
		notify(
			'success',
			'DOSSIER PDF DIBUAT & DISINKRONKAN',
			`${pages.length} halaman fisik teks terseleksi siap dikirim bersama claims.json.`
		);
	}

	function handleDownloadClaimsJson() {
		const safeName = (claimsReport.seedDomain || 'submission').replace(/[^a-z0-9.-]/gi, '_');
		const blob = new Blob([activeClaimsJsonText], { type: 'application/json;charset=utf-8' });
		const url = URL.createObjectURL(blob);
		const a = document.createElement('a');
		a.href = url;
		a.download = `${safeName}-claims.json`;
		a.click();
		setTimeout(() => URL.revokeObjectURL(url), 1000);
		notify('success', 'CLAIMS.JSON DIUNDUH', `${safeName}-claims.json (${claimsReport.byteLength} B).`);
	}

	async function handleInspectUploadedPdf(event: Event) {
		const file = (event.currentTarget as HTMLInputElement).files?.[0];
		if (!file) return;
		pdfInspectBusy = true;
		try {
			const buf = new Uint8Array(await file.arrayBuffer());
			pdfInspection = await inspectDossierPdf(buf, file.name);
		} finally {
			pdfInspectBusy = false;
		}
	}

	function loadPlaybookExamplePreset() {
		seedDomain = 'contoh-slot123.xyz';
		categoryClaim = 'judol';
		foundAt = formatIsoWithWibOffset();
		clusterText = 'slot123-login.com\nslot123-rtp.net\nslot123-vip.org';
		toolsText = 'curl, crt.sh, urlscan.io';
		aiUsedText = DEFAULT_AI_USED_STRING;
		contactEmail = 'ketua@example.com';
		actTicketRefId = 'HS-2291-XYZ';

		const nextMap: Record<string, { enabled: boolean; page: number }> = {};
		const nextNotes: Record<string, string> = {};
		let pageIdx = 2;
		for (const item of HACKATHON_303_ITEMS) {
			nextMap[item.code] = { enabled: true, page: pageIdx++ };
			nextNotes[item.code] = item.evidenceChecklist;
		}
		selectedClaimMap = nextMap;
		customEvidenceNotes = nextNotes;
		claimsEditorMode = 'builder';
		notify('info', 'CONTOH PLAYBOOK 303 DIMUAT', 'Memuat 10 item lengkap dengan contoh aturan cap 20 poin klaster.');
	}

	function downloadUniqueCandidates(format: 'csv' | 'json') {
		const list = filteredCandidates;
		if (list.length === 0) return;

		let content = '';
		let mime = 'text/csv;charset=utf-8';
		if (format === 'json') {
			mime = 'application/json;charset=utf-8';
			content = JSON.stringify(
				list.map((c) => ({
					seed_domain: c.canonical.split('/')[0] || c.canonical,
					bentuk_catat: c.canonical,
					registered_apex: c.registeredApex,
					raw_link: c.rawLink,
					valid_for_submit: c.validation.validForSubmit,
					has_http_scheme: c.validation.hasHttpScheme,
					category_claim: c.category,
					cluster_claim: c.suggestedClusters,
					suggested_claims: c.suggestedClaims,
					waktu_cek: c.timestampWita,
					bukti: c.evidenceSummary
				})),
				null,
				2
			);
		} else {
			const esc = (s: string) =>
				/[",\n\r;]/.test(s) ? `"${s.replaceAll('"', '""')}"` : s;
			const hdr = 'seed_domain,bentuk_catat,registered_apex,raw_link,valid_for_submit,cluster_claim,suggested_claims,category,waktu_cek';
			const rows = list.map((c) =>
				[
					c.canonical.split('/')[0] || c.canonical,
					c.canonical,
					c.registeredApex,
					c.rawLink,
					String(c.validation.validForSubmit),
					c.suggestedClusters.join(';'),
					c.suggestedClaims.join(';'),
					c.category,
					c.timestampWita
				]
					.map(esc)
					.join(',')
			);
			content = `${hdr}\n${rows.join('\n')}`;
		}

		const blob = new Blob([content], { type: mime });
		const url = URL.createObjectURL(blob);
		const a = document.createElement('a');
		a.href = url;
		a.download = `unique-non-duplicate-links.${format}`;
		a.click();
		setTimeout(() => URL.revokeObjectURL(url), 1000);
		notify('success', 'EKSPOR LINK UNIK', `${list.length} link/domain non-duplikat diekspor ke .${format.toUpperCase()}.`);
	}

	async function copySnippet(text: string, which: 'curl' | 'url') {
		try {
			await navigator.clipboard.writeText(text);
			if (which === 'curl') {
				curlCopied = true;
				setTimeout(() => (curlCopied = false), 1500);
			} else {
				baseUrlCopied = true;
				setTimeout(() => (baseUrlCopied = false), 1500);
			}
		} catch {}
	}
</script>

<svelte:head>
	<title>JUTAK // Playbook Hackathon 303 Workbench</title>
</svelte:head>

<div class="playbook-page">
	<section class="playbook-hero">
		<div class="hero-copy">
			<div class="hero-eyebrow mono">
				<span class="cyber-badge cyber-badge-cyan">PANDUAN RESMI · HACKATHON 303</span>
				<span class="hero-note">Selaras PDF Playbook + Aturan Link &amp; Duplikat bentuk_catat</span>
			</div>
			<h1 class="hero-title display-font">Playbook 303 &amp; Filter Link/Domain Unik</h1>
			<p class="hero-sub">
				Alur lengkap 7 langkah Hackathon 303 (Tim, Netra DeepSeek API, penyaringan hasil merge bebas duplikat <code>bentuk_catat</code> &amp; Domain Farm, validasi <code>claims.json</code> + Kotak Diabaikan, Dossier PDF teks terseleksi, dan timer jeda 5 menit).
			</p>
		</div>

		<div class="hero-actions">
			<a href="/preprocessing?mode=merge" class="cyber-btn cyber-btn-ghost">
				<CyberIcon name="layers" size={14} />
				<span>Kembali ke Merge Vault</span>
			</a>
			<button
				type="button"
				class="cyber-btn cyber-btn-primary"
				onclick={() => refreshServerFiles(selectedMediaPath)}
				disabled={loadingMedia}
			>
				<CyberIcon name="refresh" size={14} />
				<span>{loadingMedia ? 'Memuat Merge...' : 'Muat Ulang Data Merge'}</span>
			</button>
		</div>
	</section>

	<!-- Top Alert: Top 3 Skor 0 Mistakes from Page 1 -->
	<div class="rule-zero-alert" role="note">
		<CyberIcon name="alert" size={16} />
		<div>
			<strong>Tiga aturan yang paling sering bikin skor 0 (Playbook Hal. 1):</strong>
			<span>
				<code>ai_used</code> di <code>claims.json</code> tidak menyebut <code>"deepseek"</code>; bukti di PDF cuma berupa gambar scan tanpa teks; dan <code>evidence_page</code> menunjuk halaman fisik PDF yang salah.
			</span>
		</div>
	</div>

	<!-- 7-Step Playbook Roadmap Table / Cards -->
	<section class="step-strip" aria-label="7 Langkah Playbook Hackathon 303">
		{#each PLAYBOOK_STEPS as st (st.id)}
			<a href={`#${st.id}`} class="step-card">
				<span class="step-num mono">{st.num}</span>
				<div class="step-meta">
					<span class="step-title">{st.title}</span>
					<span class="step-route mono">{st.route}</span>
				</div>
			</a>
		{/each}
	</section>

	<!-- STEP 1 & 2: TEAM + NETRA DEEPSEEK API KEY -->
	<div class="two-col-grid">
		<section class="cyber-panel" id="step-1">
			<header class="cyber-panel-header">
				<div class="terminal-label">
					<CyberIcon name="shield" size={15} />
					<span>Langkah 1: Daftar &amp; Bentuk Tim</span>
				</div>
				<span class="cyber-badge">Maks 4 Anggota / Solo</span>
			</header>
			<div class="panel-pad">
				<ol class="guide-list">
					<li>Buka <code>imphnen.dev/hackaton-anti-judol</code> -> klik <strong>Ikut hackathon</strong>.</li>
					<li>Pilih <strong>Bikin tim baru</strong> (atau Gabung dengan kode tim 6 huruf teman).</li>
					<li>Centang aturan Hackathon 303, lalu klik <strong>Daftar sekarang</strong>.</li>
				</ol>
				<div class="inline-inputs">
					<label class="field-col">
						<span class="fld-lbl">Nama Tim (catatan lokal)</span>
						<input
							type="text"
							class="cyber-input"
							bind:value={teamName}
							onchange={saveTeamMeta}
							placeholder="QA-Garuda Playbook"
						/>
					</label>
					<label class="field-col">
						<span class="fld-lbl">Kode Tim (6 huruf)</span>
						<input
							type="text"
							class="cyber-input mono"
							maxlength="8"
							bind:value={teamCode}
							onchange={saveTeamMeta}
							placeholder="W6FEDA"
						/>
					</label>
				</div>
			</div>
		</section>

		<section class="cyber-panel" id="step-2">
			<header class="cyber-panel-header">
				<div class="terminal-label">
					<CyberIcon name="code" size={15} />
					<span>Langkah 2: API Key Netra &amp; Model DeepSeek</span>
				</div>
				<span class="cyber-badge badge-warn">Berlaku s/d 6 Des 23.59 WIB</span>
			</header>
			<div class="panel-pad">
				<div class="netra-meta mono">
					<div>
						<span class="fld-lbl">Base URL:</span> <code>{DEFAULT_NETRA_BASE_URL}</code>
						<button
							type="button"
							class="mini-btn"
							onclick={() => copySnippet(DEFAULT_NETRA_BASE_URL, 'url')}
						>
							{baseUrlCopied ? 'Copied' : 'Salin'}
						</button>
					</div>
					<div><span class="fld-lbl">Model wajib:</span> <code>{DEFAULT_NETRA_MODEL}</code></div>
				</div>
				<pre class="code-snippet mono">{`export NETRA_API_KEY=<tempel key dari halaman tim>
curl ${DEFAULT_NETRA_BASE_URL}/chat/completions \\
  -H "Authorization: Bearer $NETRA_API_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{"model":"${DEFAULT_NETRA_MODEL}","messages":[{"role":"user","content":"halo"}]}'`}</pre>
				<div class="snippet-foot">
					<span class="hint-text">Taruh file konteks <code>AGENTS.md</code>, <code>CLAUDE.md</code>, dan <code>CONTEXT.md</code> di folder kerja agar agent AI paham aturan lomba. Jangan pernah menempel API key ke PDF/screenshot/repo.</span>
					<button
						type="button"
						class="cyber-btn btn-xs"
						onclick={() =>
							copySnippet(
								`export NETRA_API_KEY=<key>\ncurl ${DEFAULT_NETRA_BASE_URL}/chat/completions -H "Authorization: Bearer $NETRA_API_KEY" -H "Content-Type: application/json" -d '{"model":"${DEFAULT_NETRA_MODEL}","messages":[{"role":"user","content":"halo"}]}'`,
								'curl'
							)}
					>
						<CyberIcon name={curlCopied ? 'check' : 'copy'} size={12} />
						<span>{curlCopied ? 'Tersalin' : 'Salin Contoh Curl'}</span>
					</button>
				</div>
			</div>
		</section>
	</div>

	<!-- STEP 3: UNIQUE NON-DUPLICATE LINK & DOMAIN FINDER FROM MERGED RESULTS -->
	<section class="cyber-panel" id="step-3">
		<header class="cyber-panel-header">
			<div class="header-left">
				<div class="terminal-label">
					<CyberIcon name="layers" size={16} />
					<span>Langkah 3: Cari Link / Domain Unik Non-Duplikat dari Hasil Merge</span>
				</div>
				{#if extraction}
					<span class="cyber-badge badge-ok">
						{extraction.candidates.length} Seed/Link Unik Siap Lapor
					</span>
					<span class="cyber-badge badge-warn">
						{extraction.exactDuplicatesSkipped} Duplikat bentuk_catat · {extraction.domainFarmClustersMerged} Klaster Domain Farm
					</span>
				{/if}
			</div>

			<div class="mode-pills">
				<button
					type="button"
					class="pill-btn"
					class:active={sourceMode === 'media'}
					onclick={() => (sourceMode = 'media')}
				>
					Dari File Merge / Media Server ({mediaEntries.length})
				</button>
				<button
					type="button"
					class="pill-btn"
					class:active={sourceMode === 'paste'}
					onclick={() => (sourceMode = 'paste')}
				>
					Tempel CSV / JSON / Link
				</button>
			</div>
		</header>

		<div class="panel-pad">
			{#if sourceMode === 'media'}
				<div class="merge-picker-bar">
					<label class="picker-select-wrap">
						<span class="fld-lbl">Pilih Dataset Server:</span>
						<select
							class="cyber-select mono"
							value={selectedMediaPath}
							onchange={(e) => {
								selectedMediaPath = (e.currentTarget as HTMLSelectElement).value;
								void loadSelectedMediaDataset(selectedMediaPath);
							}}
							aria-label="Pilih file merge untuk disaring link unik"
						>
							{#if mediaEntries.length === 0}
								<option value="">Belum ada file merge/upload di server</option>
							{/if}
							{#each mediaEntries as entry (entry.relative_path)}
								<option value={entry.relative_path}>
									[{entry.category.toUpperCase()}] {entry.filename} ({formatBytes(entry.size)}) - media/{entry.relative_path}
								</option>
							{/each}
						</select>
					</label>

					<button
						type="button"
						class="cyber-btn btn-xs"
						disabled={!selectedMediaPath}
						onclick={() => void loadSelectedMediaDataset(selectedMediaPath)}
					>
						Muat Ulang File
					</button>
				</div>

				{#if loadingFileProgress}
					<PreviewProgressBar
						mode="loading"
						percent={loadingFileProgress.percent}
						title="Memuat dataset merge untuk ekstraksi link/domain unik..."
						loadedBytes={loadingFileProgress.loadedBytes}
						totalBytes={loadingFileProgress.totalBytes}
					/>
				{:else if loadFileError}
					<PreviewProgressBar
						mode="error"
						percent={0}
						title="Gagal memuat dataset server"
						detail={loadFileError}
					/>
				{/if}
			{:else}
				<textarea
					class="paste-area mono"
					bind:value={pastedDatasetText}
					rows="5"
					placeholder={"Tempel CSV/JSON hasil merge di sini, contoh:\nlink,kategori,catatan\nhttps://www.TokoBudi.id/,judol,aktif\nhttp://TOKOBUDI.id/?utm=ig#promo,judol,duplikat"}
				></textarea>
			{/if}

			<div class="filter-bar">
				<label class="check-inline" title="Aturan Hal. 14 PDF: a.slot123.xyz & b.slot123.xyz satu domain terdaftar dikelompokkan jadi cluster_claim">
					<input type="checkbox" class="cyber-checkbox" bind:checked={groupDomainFarm} />
					<span>Kelompokkan <strong>Domain Farm</strong> (apex sama -> <code>cluster_claim</code>)</span>
				</label>
				<label class="check-inline" title="Buang entri >300 karakter, port, user:pass, IP/localhost sesuai aturan Entri yang sah">
					<input type="checkbox" class="cyber-checkbox" bind:checked={excludeRuleInvalid} />
					<span>Saring hanya yang lolos aturan port/IP/300 char</span>
				</label>

				<div class="filter-right">
					<input
						type="search"
						class="cyber-input search-small mono"
						bind:value={filterCandidateQuery}
						placeholder="Cari domain / bentuk_catat..."
					/>
					<button
						type="button"
						class="cyber-btn btn-xs"
						disabled={filteredCandidates.length === 0}
						onclick={() => downloadUniqueCandidates('csv')}
					>
						<CyberIcon name="download" size={12} />
						<span>Ekspor Unik .CSV</span>
					</button>
					<button
						type="button"
						class="cyber-btn cyber-btn-primary btn-xs"
						disabled={filteredCandidates.length === 0}
						onclick={() => downloadUniqueCandidates('json')}
					>
						<CyberIcon name="download" size={12} />
						<span>Ekspor Unik .JSON</span>
					</button>
				</div>
			</div>

			{#if extraction}
				<div class="audit-stat-grid">
					<div class="audit-tile">
						<span class="tile-label">Baris Diperiksa</span>
						<span class="tile-val display-font">{extraction.totalScanned}</span>
					</div>
					<div class="audit-tile">
						<span class="tile-label">Duplikat bentuk_catat</span>
						<span class="tile-val display-font val-warn">{extraction.exactDuplicatesSkipped}</span>
					</div>
					<div class="audit-tile">
						<span class="tile-label">Klaster Domain Farm</span>
						<span class="tile-val display-font">{extraction.domainFarmClustersMerged}</span>
					</div>
					<div class="audit-tile">
						<span class="tile-label">Unik Non-Duplikat</span>
						<span class="tile-val display-font val-ok">{extraction.candidates.length}</span>
					</div>
				</div>

				{#if filteredCandidates.length > 0}
					<div class="cand-table-wrap">
						<table class="cand-table mono">
							<thead>
								<tr>
									<th>#</th>
									<th>Bentuk Catat (Unik)</th>
									<th>Apex Domain</th>
									<th>Aturan Sah</th>
									<th>Klaster / Klaim Disarankan</th>
									<th>Aksi</th>
								</tr>
							</thead>
							<tbody>
								{#each visibleCandidates as cand (`${cand.row}-${cand.canonical}`)}
									<tr>
										<td>{cand.row}</td>
										<td>
											<div class="cand-main">{cand.canonical}</div>
											<div class="cand-raw" title={cand.rawLink}>{cand.rawLink}</div>
										</td>
										<td>{cand.registeredApex}</td>
										<td>
											{#if cand.validation.validForSubmit}
												<span class="tag-pill tag-ok">SAH (http/https)</span>
											{:else if cand.validation.structurallyValid}
												<span class="tag-pill tag-warn">Tanpa http/https</span>
											{:else}
												<span class="tag-pill tag-err">{cand.validation.reasons[0]}</span>
											{/if}
										</td>
										<td>
											<div class="claim-chips">
												{#each cand.suggestedClaims as sc (sc)}
													<span class="mini-chip">{sc}</span>
												{/each}
												{#if cand.suggestedClusters.length > 0}
													<span class="mini-chip chip-cluster">
														+{cand.suggestedClusters.length} mirror
													</span>
												{/if}
											</div>
										</td>
										<td>
											<button
												type="button"
												class="cyber-btn btn-xs"
												onclick={() => applyUniqueCandidateToBuilder(cand)}
											>
												Pakai -&gt; Builder
											</button>
										</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>

					{#if totalCandidatePages > 1}
						<div class="pager-row mono">
							<span>
								Menampilkan {safeCandidatePage * CANDIDATES_PER_PAGE + 1}–{Math.min((safeCandidatePage + 1) * CANDIDATES_PER_PAGE, filteredCandidates.length)} dari {filteredCandidates.length} seed unik
							</span>
							<div class="pager-btns">
								<button
									type="button"
									class="mini-btn"
									disabled={safeCandidatePage <= 0}
									onclick={() => (candidatePage = Math.max(0, safeCandidatePage - 1))}
								>
									Prev
								</button>
								<span>{safeCandidatePage + 1} / {totalCandidatePages}</span>
								<button
									type="button"
									class="mini-btn"
									disabled={safeCandidatePage >= totalCandidatePages - 1}
									onclick={() => (candidatePage = Math.min(totalCandidatePages - 1, safeCandidatePage + 1))}
								>
									Next
								</button>
							</div>
						</div>
					{/if}
				{/if}
			{/if}
		</div>
	</section>

	<!-- STEP 4, 5 & 6: CLAIMS.JSON BUILDER, DOSSIER PDF INSPECTOR/GENERATOR & KOTAK DIABAIKAN -->
	<div class="two-col-grid" id="step-4">
		<section class="cyber-panel">
			<header class="cyber-panel-header">
				<div class="terminal-label">
					<CyberIcon name="file-code" size={15} />
					<span>Langkah 4: Builder &amp; Validator claims.json</span>
				</div>
				<div class="row-gap">
					<button type="button" class="mini-btn" onclick={loadPlaybookExamplePreset}>
						Contoh 10 Item
					</button>
					<div class="mode-pills">
						<button
							type="button"
							class="pill-btn"
							class:active={claimsEditorMode === 'builder'}
							onclick={() => switchClaimsMode('builder')}
						>
							Visual Form
						</button>
						<button
							type="button"
							class="pill-btn"
							class:active={claimsEditorMode === 'raw'}
							onclick={() => switchClaimsMode('raw')}
						>
							Raw JSON
						</button>
					</div>
				</div>
			</header>

			<div class="panel-pad">
				{#if claimsEditorMode === 'builder'}
					<div class="inline-inputs">
						<label class="field-col">
							<span class="fld-lbl">seed_domain *</span>
							<input type="text" class="cyber-input mono" bind:value={seedDomain} />
						</label>
						<label class="field-col">
							<span class="fld-lbl">category_claim</span>
							<input type="text" class="cyber-input mono" bind:value={categoryClaim} />
						</label>
					</div>

					<div class="inline-inputs">
						<label class="field-col">
							<span class="fld-lbl">found_at (ISO +07:00)</span>
							<div class="row-gap">
								<input type="text" class="cyber-input mono" bind:value={foundAt} />
								<button
									type="button"
									class="mini-btn"
									onclick={() => (foundAt = formatIsoWithWibOffset())}
								>
									Now WIB
								</button>
							</div>
						</label>
						<label class="field-col">
							<span class="fld-lbl">contact (opsional)</span>
							<input type="text" class="cyber-input mono" bind:value={contactEmail} />
						</label>
					</div>

					<label class="field-col">
						<span class="fld-lbl">ai_used (WAJIB menyebut "deepseek"!)</span>
						<input type="text" class="cyber-input mono" bind:value={aiUsedText} />
					</label>

					<div class="inline-inputs">
						<label class="field-col">
							<span class="fld-lbl">cluster_claim (domain 1 klaster, pisah baris/koma)</span>
							<textarea class="cyber-input mono" rows="2" bind:value={clusterText}></textarea>
						</label>
						<label class="field-col">
							<span class="fld-lbl">tools_used</span>
							<textarea class="cyber-input mono" rows="2" bind:value={toolsText}></textarea>
						</label>
					</div>

					<div class="claims-catalog">
						<div class="catalog-head">
							<span class="fld-lbl">Item Bukti (<code>claims</code>) — Nomor halaman menunjuk halaman fisik PDF</span>
							<button
								type="button"
								class="cyber-btn btn-xs"
								onclick={handleGenerateAndDownloadPdf}
							>
								<CyberIcon name="download" size={12} />
								<span>Buat &amp; Unduh Dossier PDF Sinkron</span>
							</button>
						</div>

						{#each HACKATHON_303_ITEMS as spec (spec.code)}
							{@const st = selectedClaimMap[spec.code]}
							<div class="claim-item-row" class:enabled={Boolean(st?.enabled)}>
								<label class="claim-check">
									<input
										type="checkbox"
										class="cyber-checkbox"
										checked={Boolean(st?.enabled)}
										onchange={() => toggleClaimItem(spec.code)}
									/>
									<span class="mono claim-code">{spec.code}</span>
									<span class="tag-pill">{spec.points}p · {spec.evalClass}</span>
								</label>
								<span class="claim-desc">{spec.description}</span>
								{#if st?.enabled}
									<div class="claim-inputs">
										<label class="page-lbl mono">
											<span>Hal.</span>
											<input
												type="number"
												class="page-num-inp"
												min="1"
												value={st.page}
												onchange={(e) => setClaimPage(spec.code, Number((e.currentTarget as HTMLInputElement).value))}
											/>
										</label>
										{#if spec.requiresRefId}
											<input
												type="text"
												class="cyber-input ref-inp mono"
												placeholder="ref_id wajib"
												bind:value={actTicketRefId}
											/>
										{/if}
									</div>
									<input
										type="text"
										class="cyber-input note-inp mono"
										placeholder={`Teks bukti PDF Hal. ${st.page}: ${spec.evidenceChecklist}`}
										bind:value={customEvidenceNotes[spec.code]}
									/>
								{/if}
							</div>
						{/each}
					</div>
				{:else}
					<textarea
						class="raw-json-area mono"
						rows="18"
						bind:value={rawClaimsJson}
					></textarea>
				{/if}

				<div class="action-footer">
					<span class="byte-meter mono">
						{claimsReport.byteLength} / {CLAIMS_JSON_MAX_BYTES} B · {claimsReport.acceptedClaims.length} / {CLAIMS_MAX_ITEMS} item
					</span>
					<button
						type="button"
						class="cyber-btn cyber-btn-primary btn-xs"
						disabled={!claimsReport.jsonValid}
						onclick={handleDownloadClaimsJson}
					>
						<CyberIcon name="download" size={12} />
						<span>Unduh claims.json</span>
					</button>
				</div>
			</div>
		</section>

		<!-- STEP 5 & 6: LIVE PREVIEW, KOTAK DIABAIKAN & DOSSIER PDF INSPECTOR -->
		<section class="cyber-panel" id="step-5">
			<header class="cyber-panel-header">
				<div class="terminal-label">
					<CyberIcon name="eye" size={15} />
					<span>Langkah 5 &amp; 6: Dossier PDF, Preview Skor &amp; Kotak Diabaikan</span>
				</div>
				<span
					class="cyber-badge"
					class:badge-ok={claimsReport.blockingErrors.length === 0 && claimsReport.ignoredItems.length === 0}
					class:badge-danger={claimsReport.blockingErrors.length > 0}
				>
					{claimsReport.effectiveClusterPoints} Poin Klaster (Cap 20)
				</span>
			</header>

			<div class="panel-pad" id="step-6">
				<div class="score-summary-grid">
					<div class="audit-tile">
						<span class="tile-label">Item Diterima</span>
						<span class="tile-val display-font">{claimsReport.acceptedClaims.length}</span>
					</div>
					<div class="audit-tile">
						<span class="tile-label">Total Poin Mentah</span>
						<span class="tile-val display-font">{claimsReport.rawPoints}</span>
					</div>
					<div class="audit-tile">
						<span class="tile-label">Dipotong Cap Klaster</span>
						<span class="tile-val display-font val-warn">-{claimsReport.clusterCapCut}</span>
					</div>
					<div class="audit-tile">
						<span class="tile-label">Nilai Klaster (Maks 20)</span>
						<span class="tile-val display-font val-ok">{claimsReport.effectiveClusterPoints}</span>
					</div>
				</div>

				<div class="hint-text mono">
					Aturan Satu Paket Pembayaran (Hal. 14): bila item PAY_BANK/QRIS/VA dihitung paket terbaik saja -> estimasi {claimsReport.paymentBestOnlyPoints} poin mentah (cap klaster tetap maks 20 poin).
				</div>

				{#if claimsReport.warnings.length > 0}
					<div class="ignored-box box-warn" role="status">
						<strong>Catatan Aturan ({claimsReport.warnings.length}):</strong>
						<ul>
							{#each claimsReport.warnings as w (w)}
								<li>{w}</li>
							{/each}
						</ul>
					</div>
				{/if}

				{#if claimsReport.blockingErrors.length > 0}
					<div class="ignored-box box-err" role="alert">
						<strong>Blokir Submission:</strong>
						<ul>
							{#each claimsReport.blockingErrors as err (err)}
								<li>{err}</li>
							{/each}
						</ul>
					</div>
				{/if}

				{#if claimsReport.ignoredItems.length > 0}
					<div class="ignored-box box-warn" role="alert">
						<strong>Kotak Diabaikan ({claimsReport.ignoredItems.length} item bernilai 0):</strong>
						<ul>
							{#each claimsReport.ignoredItems as ig (`${ig.index}-${ig.itemCode}`)}
								<li><code>{ig.itemCode}</code>: {ig.reason}</li>
							{/each}
						</ul>
					</div>
				{/if}

				<div class="pdf-check-box">
					<div class="catalog-head">
						<span class="fld-lbl">Verifikator Dossier PDF (Maks 25 MB, Teks Dapat Diseleksi)</span>
						<label class="cyber-btn btn-xs upload-lbl">
							<CyberIcon name="upload" size={12} />
							<span>{pdfInspectBusy ? 'Memeriksa...' : 'Pilih File PDF'}</span>
							<input type="file" accept="application/pdf,.pdf" hidden onchange={handleInspectUploadedPdf} />
						</label>
					</div>

					{#if pdfInspection}
						<div class="pdf-report mono">
							<div><strong>File:</strong> {pdfInspection.filename} ({formatBytes(pdfInspection.sizeBytes)})</div>
							<div>
								<strong>Status Halaman:</strong> {pdfInspection.pageCount} halaman fisik ·
								<span class:val-ok={pdfInspection.hasSelectableText} class:val-err={!pdfInspection.hasSelectableText}>
									{pdfInspection.hasSelectableText
										? `Teks terseleksi OK (${pdfInspection.textObjectCount} blok teks)`
										: 'PERINGATAN: Tidak terdeteksi objek teks (kemungkinan scan gambar!)'}
								</span>
							</div>
							{#if pdfInspection.sampleText}
								<div class="pdf-sample">Cuplikan teks: "{pdfInspection.sampleText}"</div>
							{/if}
							{#if pdfInspection.leakWarnings.length > 0}
								<div class="val-err">{pdfInspection.leakWarnings.join(' · ')}</div>
							{/if}
						</div>
					{:else}
						<div class="hint-text">
							Unggah file Dossier PDF kamu di sini untuk memverifikasi jumlah halaman fisik, memastikan bukan PDF scan gambar, dan mencocokkan nomor <code>evidence_page</code> — atau klik "Buat &amp; Unduh Dossier PDF Sinkron".
						</div>
					{/if}
				</div>

				<!-- JSON Preview Card -->
				<details class="json-details">
					<summary class="mono">Pratinjau JSON claims.json ({claimsReport.byteLength} B)</summary>
					<pre class="code-snippet mono">{activeClaimsJsonText}</pre>
				</details>
			</div>
		</section>
	</div>

	<!-- STEP 7: 5-MINUTE COOLDOWN, MAX 5 UPDATES PER SEED & FINAL CHECKLIST -->
	<section class="cyber-panel" id="step-7">
		<header class="cyber-panel-header">
			<div class="terminal-label">
				<CyberIcon name="shield" size={15} />
				<span>Langkah 7: Jeda 5 Menit, Update Maks 5x per Seed &amp; Checklist Sebelum Kirim</span>
			</div>
			<span class="cyber-badge mono">
				Total Submit: {totalSubmissionCount} {totalSubmissionCount >= 60 ? '(Submit ke-61+ x0.5)' : ''} · Operator unik: {distinctOperatorCount} {distinctOperatorCount > 4 ? '(Ke-5+ x0.5)' : ''}
			</span>
		</header>

		<div class="panel-pad">
			{#if remainingCooldownSec > 0}
				<div class="cooldown-banner mono" role="status">
					<span>
						⏳ Submit berikutnya, baru atau update, bisa dikirim dalam <strong>{formatCountdown(remainingCooldownSec)}</strong>. Pilih file dan tombol kirim dikunci sampai jeda selesai.
					</span>
					<button type="button" class="mini-btn" onclick={resetCooldownTimer}>Reset Timer</button>
				</div>
			{/if}

			<div class="submit-tracker-bar">
				<div class="tracker-info mono">
					<span>
						Seed aktif: <strong>{claimsReport.seedDomain || '—'}</strong> ·
						{#if currentSeedIsUpdate}
							Mode: <strong>Update ke-{currentSeedUpdatesUsed + 1} dari {MAX_UPDATES_PER_SEED}</strong> (sisa {Math.max(0, MAX_UPDATES_PER_SEED - currentSeedUpdatesUsed)} update)
						{:else}
							Mode: <strong>Submission Baru</strong>
						{/if}
					</span>
				</div>
				<div class="row-gap">
					<button
						type="button"
						class="cyber-btn cyber-btn-primary btn-xs"
						disabled={remainingCooldownSec > 0 || (currentSeedIsUpdate && currentSeedOverUpdateLimit) || claimsReport.blockingErrors.length > 0}
						onclick={recordSubmittedEntry}
					>
						{currentSeedIsUpdate
							? `Catat Update ke-${currentSeedUpdatesUsed + 1} & Mulai Jeda 5 Menit`
							: 'Catat Submit Baru & Mulai Jeda 5 Menit'}
					</button>
					{#if submissionHistory.length > 0}
						<button type="button" class="cyber-btn cyber-btn-ghost btn-xs" onclick={clearSubmissionHistory}>
							Hapus Riwayat
						</button>
					{/if}
				</div>
			</div>

			<div class="checklist-grid">
				<div class="check-item" class:ok={claimsReport.hasValidSeedDomain}>
					{claimsReport.hasValidSeedDomain ? '✅' : '☐'} <code>seed_domain</code> benar (update harus persis sama)
				</div>
				<div class="check-item" class:ok={claimsReport.hasDeepseekAi}>
					{claimsReport.hasDeepseekAi ? '✅' : '☐'} <code>ai_used</code> menyebut <code>deepseek</code>
				</div>
				<div class="check-item" class:ok={!pdfInspection || pdfInspection.hasSelectableText}>
					{!pdfInspection || pdfInspection.hasSelectableText ? '✅' : '☐'} Setiap halaman bukti berisi judul &amp; teks terseleksi
				</div>
				<div class="check-item" class:ok={claimsReport.ignoredItems.length === 0 && claimsReport.acceptedClaims.length > 0}>
					{claimsReport.ignoredItems.length === 0 && claimsReport.acceptedClaims.length > 0 ? '✅' : '☐'} Preview bebas dari Kotak Diabaikan &amp; <code>evidence_page</code> tepat
				</div>
				<div class="check-item" class:ok={!claimsReport.apiKeyLeakDetected && (!pdfInspection || pdfInspection.leakWarnings.length === 0)}>
					{!claimsReport.apiKeyLeakDetected ? '✅' : '☐'} API key tidak ikut masuk ke PDF, JSON, screenshot, atau repo
				</div>
				<div class="check-item" class:ok={remainingCooldownSec === 0}>
					{remainingCooldownSec === 0 ? '✅' : '⏳'} Tidak sedang dalam masa jeda 5 menit
				</div>
			</div>
		</div>
	</section>
</div>

<style>
	.playbook-page {
		display: flex;
		flex-direction: column;
		gap: 1rem;
	}

	.playbook-hero {
		display: flex;
		align-items: flex-end;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.9rem;
	}

	.hero-eyebrow {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.5rem;
		font-size: 0.72rem;
	}

	.hero-note {
		color: var(--text-muted);
	}

	.hero-title {
		margin: 0.25rem 0 0;
		font-size: clamp(1.4rem, 2.5vw, 1.9rem);
		color: var(--text-heading);
	}

	.hero-sub {
		margin: 0.28rem 0 0;
		max-width: 78ch;
		font-size: 0.85rem;
		color: var(--text-secondary);
		line-height: 1.5;
	}

	.hero-actions {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.rule-zero-alert {
		display: flex;
		align-items: flex-start;
		gap: 0.6rem;
		padding: 0.72rem 0.95rem;
		border-radius: var(--radius-md);
		background: rgba(245, 158, 11, 0.12);
		border: 1px solid rgba(245, 158, 11, 0.4);
		color: var(--text-primary);
		font-size: 0.78rem;
		line-height: 1.5;
	}

	.step-strip {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(175px, 1fr));
		gap: 0.55rem;
	}

	.step-card {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		padding: 0.55rem 0.75rem;
		border-radius: var(--radius-sm);
		background: var(--bg-panel);
		border: 1px solid var(--border-dim);
		text-decoration: none;
		color: var(--text-primary);
		transition: border-color 140ms ease;
	}

	.step-card:hover {
		border-color: var(--cyber-sky);
	}

	.step-num {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 24px;
		height: 24px;
		border-radius: 999px;
		background: linear-gradient(135deg, #0284c7, #2563eb);
		color: #ffffff;
		font-size: 0.74rem;
		font-weight: 700;
		flex-shrink: 0;
	}

	.step-meta {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	.step-title {
		font-size: 0.75rem;
		font-weight: 700;
		color: var(--text-heading);
	}

	.step-route {
		font-size: 0.66rem;
		color: var(--text-muted);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.two-col-grid {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 1rem;
	}

	.panel-pad {
		padding: 0.9rem 1rem;
		display: flex;
		flex-direction: column;
		gap: 0.75rem;
	}

	.header-left {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.45rem;
	}

	.guide-list {
		margin: 0;
		padding-left: 1.2rem;
		font-size: 0.79rem;
		color: var(--text-secondary);
		line-height: 1.65;
	}

	.inline-inputs {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.65rem;
	}

	.field-col {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
	}

	.fld-lbl {
		font-size: 0.7rem;
		font-weight: 600;
		color: var(--text-secondary);
	}

	.row-gap {
		display: flex;
		align-items: center;
		gap: 0.4rem;
	}

	.netra-meta {
		display: flex;
		flex-direction: column;
		gap: 0.28rem;
		font-size: 0.73rem;
	}

	.code-snippet {
		margin: 0;
		padding: 0.6rem 0.75rem;
		border-radius: var(--radius-sm);
		background: var(--bg-input);
		border: 1px solid var(--border-subtle);
		font-size: 0.7rem;
		line-height: 1.5;
		overflow-x: auto;
		color: var(--text-primary);
	}

	.snippet-foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.hint-text {
		font-size: 0.72rem;
		color: var(--text-muted);
	}

	.mode-pills {
		display: inline-flex;
		padding: 2px;
		border-radius: 6px;
		background: var(--bg-input);
		border: 1px solid var(--border-dim);
		gap: 2px;
	}

	.pill-btn {
		padding: 0.24rem 0.6rem;
		border: none;
		border-radius: 4px;
		background: transparent;
		color: var(--text-secondary);
		font-size: 0.71rem;
		font-weight: 600;
		cursor: pointer;
	}

	.pill-btn.active {
		background: linear-gradient(135deg, #0284c7, #2563eb);
		color: #ffffff;
	}

	.merge-picker-bar {
		display: flex;
		align-items: flex-end;
		flex-wrap: wrap;
		gap: 0.6rem;
	}

	.picker-select-wrap {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
		flex: 1 1 360px;
	}

	.cyber-select {
		padding: 0.36rem 0.55rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-dim);
		background: var(--bg-input);
		color: var(--text-primary);
		font-size: 0.74rem;
	}

	.paste-area,
	.raw-json-area {
		width: 100%;
		padding: 0.55rem 0.75rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-dim);
		background: var(--bg-input);
		color: var(--text-primary);
		font-size: 0.74rem;
		line-height: 1.45;
		resize: vertical;
	}

	.filter-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.55rem 0.8rem;
	}

	.check-inline {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.74rem;
		color: var(--text-secondary);
		cursor: pointer;
	}

	.filter-right {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.search-small {
		padding: 0.28rem 0.55rem;
		font-size: 0.72rem;
		width: 210px;
	}

	.audit-stat-grid,
	.score-summary-grid {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 0.6rem;
	}

	.audit-tile {
		display: flex;
		flex-direction: column;
		gap: 0.14rem;
		padding: 0.55rem 0.7rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-subtle);
	}

	.tile-label {
		font-size: 0.66rem;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--text-muted);
	}

	.tile-val {
		font-size: 1.08rem;
		font-weight: 700;
		color: var(--text-heading);
	}

	.val-ok {
		color: var(--status-ok);
	}

	.val-warn {
		color: #f59e0b;
	}

	.val-err {
		color: var(--status-danger);
	}

	.badge-ok {
		color: var(--status-ok);
		border-color: rgba(16, 185, 129, 0.35);
	}

	.badge-warn {
		color: #f59e0b;
		border-color: rgba(245, 158, 11, 0.4);
	}

	.badge-danger {
		color: var(--status-danger);
		border-color: rgba(239, 68, 68, 0.4);
	}

	.cand-table-wrap {
		max-height: 360px;
		overflow: auto;
		border: 1px solid var(--border-subtle);
		border-radius: var(--radius-sm);
	}

	.cand-table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.71rem;
	}

	.cand-table th {
		position: sticky;
		top: 0;
		z-index: 2;
		text-align: left;
		padding: 0.48rem 0.6rem;
		background: var(--bg-subheader);
		color: var(--text-secondary);
		border-bottom: 1px solid var(--border-dim);
	}

	.cand-table td {
		padding: 0.46rem 0.6rem;
		border-bottom: 1px solid var(--border-subtle);
		vertical-align: top;
	}

	.cand-main {
		font-weight: 700;
		color: var(--cyber-cyan);
		word-break: break-all;
	}

	.cand-raw {
		font-size: 0.65rem;
		color: var(--text-muted);
		max-width: 260px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.tag-pill,
	.mini-chip {
		display: inline-block;
		padding: 0.08rem 0.38rem;
		border-radius: 5px;
		font-size: 0.64rem;
		font-weight: 600;
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
	}

	.tag-ok {
		color: var(--status-ok);
		border-color: rgba(16, 185, 129, 0.4);
	}

	.tag-warn {
		color: #f59e0b;
		border-color: rgba(245, 158, 11, 0.4);
	}

	.tag-err {
		color: var(--status-danger);
		border-color: rgba(239, 68, 68, 0.4);
	}

	.claim-chips {
		display: flex;
		flex-wrap: wrap;
		gap: 0.24rem;
	}

	.chip-cluster {
		color: var(--cyber-cyan);
		border-color: rgba(56, 189, 248, 0.35);
	}

	.pager-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		font-size: 0.71rem;
		color: var(--text-muted);
	}

	.pager-btns {
		display: inline-flex;
		align-items: center;
		gap: 0.45rem;
	}

	.mini-btn {
		padding: 0.18rem 0.48rem;
		border-radius: 5px;
		border: 1px solid var(--border-dim);
		background: var(--btn-bg);
		color: var(--text-secondary);
		font-size: 0.68rem;
		font-weight: 600;
		cursor: pointer;
	}

	.mini-btn:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}

	.claims-catalog {
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
	}

	.catalog-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.45rem;
	}

	.claim-item-row {
		display: grid;
		grid-template-columns: auto 1fr auto;
		align-items: center;
		gap: 0.45rem 0.65rem;
		padding: 0.4rem 0.6rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-subtle);
		font-size: 0.72rem;
	}

	.claim-item-row.enabled {
		border-color: rgba(56, 189, 248, 0.4);
	}

	.claim-check {
		display: inline-flex;
		align-items: center;
		gap: 0.38rem;
		cursor: pointer;
	}

	.claim-code {
		font-weight: 700;
		color: var(--text-heading);
	}

	.claim-desc {
		color: var(--text-secondary);
		font-size: 0.69rem;
	}

	.claim-inputs {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
	}

	.page-lbl {
		display: inline-flex;
		align-items: center;
		gap: 0.25rem;
		font-size: 0.69rem;
	}

	.page-num-inp {
		width: 48px;
		padding: 0.16rem 0.3rem;
		border-radius: 5px;
		border: 1px solid var(--border-dim);
		background: var(--bg-input);
		color: var(--text-primary);
		font-family: var(--font-mono);
		font-size: 0.7rem;
	}

	.ref-inp {
		width: 118px;
		padding: 0.16rem 0.35rem;
		font-size: 0.7rem;
	}

	.note-inp {
		grid-column: 1 / -1;
		padding: 0.24rem 0.5rem;
		font-size: 0.69rem;
	}

	.action-footer {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
	}

	.byte-meter {
		font-size: 0.71rem;
		color: var(--text-muted);
	}

	.ignored-box {
		padding: 0.6rem 0.78rem;
		border-radius: var(--radius-sm);
		font-size: 0.74rem;
		line-height: 1.5;
	}

	.ignored-box ul {
		margin: 0.3rem 0 0;
		padding-left: 1.15rem;
	}

	.box-warn {
		background: rgba(245, 158, 11, 0.12);
		border: 1px solid rgba(245, 158, 11, 0.4);
	}

	.box-err {
		background: var(--btn-danger-bg);
		border: 1px solid var(--btn-danger-border);
		color: var(--status-danger);
	}

	.pdf-check-box {
		display: flex;
		flex-direction: column;
		gap: 0.45rem;
		padding: 0.65rem 0.8rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-subtle);
	}

	.upload-lbl {
		cursor: pointer;
	}

	.pdf-report {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
		font-size: 0.71rem;
	}

	.pdf-sample {
		color: var(--text-muted);
		font-size: 0.67rem;
		word-break: break-word;
	}

	.json-details {
		font-size: 0.72rem;
	}

	.json-details summary {
		cursor: pointer;
		font-weight: 600;
		color: var(--text-secondary);
		margin-bottom: 0.35rem;
	}

	.cooldown-banner {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.5rem;
		padding: 0.62rem 0.85rem;
		border-radius: var(--radius-sm);
		background: rgba(245, 158, 11, 0.16);
		border: 1px solid rgba(245, 158, 11, 0.55);
		font-size: 0.75rem;
	}

	.submit-tracker-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.55rem;
		padding: 0.58rem 0.78rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-subtle);
		font-size: 0.74rem;
	}

	.checklist-grid {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
		gap: 0.45rem;
	}

	.check-item {
		padding: 0.46rem 0.65rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-subtle);
		font-size: 0.73rem;
		color: var(--text-secondary);
	}

	.check-item.ok {
		border-color: rgba(16, 185, 129, 0.35);
		color: var(--text-primary);
	}

	.btn-xs {
		padding: 0.28rem 0.6rem;
		font-size: 0.72rem;
	}

	@media (max-width: 960px) {
		.two-col-grid,
		.inline-inputs,
		.audit-stat-grid,
		.score-summary-grid,
		.claim-item-row {
			grid-template-columns: 1fr;
		}
	}
</style>
