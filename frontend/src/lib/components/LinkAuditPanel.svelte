<script lang="ts">
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import {
		validateCompetitionLink,
		type CanonicalClaimMatch,
		type DatasetLinkAudit
	} from '#lib/utils/attackHelpers.ts';

	interface Props {
		audit: DatasetLinkAudit | null;
		isBusy?: boolean;
		expanded?: boolean;
		selectedColumn?: string;
		respectRejectedStatus?: boolean;
		canDeduplicate?: boolean;
		isDeduplicating?: boolean;
		onReaudit?: (column: string, respectRejected: boolean) => void;
		onDeduplicate?: () => void;
		onJumpToLine?: (line: number) => void;
		onCheckCandidate?: (
			candidate: string,
			column: string,
			respectRejected: boolean
		) => Promise<CanonicalClaimMatch> | CanonicalClaimMatch;
	}

	type AuditTab = 'duplicates' | 'invalid' | 'mismatch';

	let {
		audit = null,
		isBusy = false,
		expanded = $bindable(false),
		selectedColumn = $bindable('auto'),
		respectRejectedStatus = $bindable(false),
		canDeduplicate = false,
		isDeduplicating = false,
		onReaudit,
		onDeduplicate,
		onJumpToLine,
		onCheckCandidate
	}: Props = $props();

	const TEST_SAMPLES = [
		'https://www.TokoBudi.id/',
		'http://TOKOBUDI.id/?utm=ig#promo',
		'tokobudi.id/produk',
		'tokobudi.id/Produk',
		'blog.tokobudi.id'
	];

	const ITEMS_PER_VIEW_PAGE = 25;

	let activeTab = $state<AuditTab>('duplicates');
	let filterQuery = $state('');
	let viewPage = $state(0);

	// "Coba sendiri: tulis link, lihat bentuk yang dicatat" interactive tester
	let candidateInput = $state('https://www.TokoBudi.id/');
	let candidateValidation = $derived(validateCompetitionLink(candidateInput));
	let datasetClaim = $state<CanonicalClaimMatch | null>(null);
	let checkingClaim = $state(false);
	let claimTimer: number | null = null;

	$effect(() => {
		const cand = candidateValidation.canonical;
		const col = selectedColumn;
		const rej = respectRejectedStatus;
		const fn = onCheckCandidate;
		const _auditRef = audit;

		if (claimTimer !== null) {
			window.clearTimeout(claimTimer);
			claimTimer = null;
		}
		if (!cand || !fn || !_auditRef) {
			datasetClaim = null;
			checkingClaim = false;
			return;
		}

		checkingClaim = true;
		claimTimer = window.setTimeout(async () => {
			claimTimer = null;
			try {
				const res = await fn(cand, col, rej);
				if (candidateValidation.canonical === cand) {
					datasetClaim = res;
				}
			} finally {
				checkingClaim = false;
			}
		}, 90);

		return () => {
			if (claimTimer !== null) {
				window.clearTimeout(claimTimer);
				claimTimer = null;
			}
		};
	});

	let normalizedQuery = $derived(filterQuery.trim().toLowerCase());

	let filteredDuplicateGroups = $derived.by(() => {
		const groups = audit?.duplicateGroups ?? [];
		if (!normalizedQuery) return groups;
		return groups.filter(
			(g) =>
				g.canonical.toLowerCase().includes(normalizedQuery) ||
				g.firstRaw.toLowerCase().includes(normalizedQuery) ||
				g.duplicateRows.some((d) => d.raw.toLowerCase().includes(normalizedQuery))
		);
	});

	let filteredInvalidSamples = $derived.by(() => {
		const items = audit?.invalidSamples ?? [];
		if (!normalizedQuery) return items;
		return items.filter(
			(it) =>
				it.raw.toLowerCase().includes(normalizedQuery) ||
				it.canonical.toLowerCase().includes(normalizedQuery) ||
				it.reasons.some((r) => r.toLowerCase().includes(normalizedQuery))
		);
	});

	let filteredMismatchSamples = $derived.by(() => {
		const items = audit?.mismatchSamples ?? [];
		if (!normalizedQuery) return items;
		return items.filter(
			(it) =>
				it.link.toLowerCase().includes(normalizedQuery) ||
				it.expectedCanonical.toLowerCase().includes(normalizedQuery) ||
				it.actualBentukCatat.toLowerCase().includes(normalizedQuery)
		);
	});

	let activeTotalItems = $derived(
		activeTab === 'duplicates'
			? filteredDuplicateGroups.length
			: activeTab === 'invalid'
				? filteredInvalidSamples.length
				: filteredMismatchSamples.length
	);
	let totalViewPages = $derived(Math.max(1, Math.ceil(activeTotalItems / ITEMS_PER_VIEW_PAGE)));
	let clampedViewPage = $derived(Math.min(viewPage, totalViewPages - 1));
	let pageStart = $derived(clampedViewPage * ITEMS_PER_VIEW_PAGE);
	let pageEnd = $derived(pageStart + ITEMS_PER_VIEW_PAGE);

	$effect(() => {
		const _q = normalizedQuery;
		const _t = activeTab;
		void _q;
		void _t;
		viewPage = 0;
	});

	function handleColumnChange(event: Event) {
		const nextCol = (event.currentTarget as HTMLSelectElement).value;
		selectedColumn = nextCol;
		onReaudit?.(nextCol, respectRejectedStatus);
	}

	function handleRejectedToggle(event: Event) {
		const nextVal = (event.currentTarget as HTMLInputElement).checked;
		respectRejectedStatus = nextVal;
		onReaudit?.(selectedColumn, nextVal);
	}
</script>

<section class="cyber-panel link-audit-panel" aria-labelledby="link-audit-heading">
	<header class="cyber-panel-header audit-header">
		<div class="header-left">
			<div class="terminal-label" id="link-audit-heading">
				<CyberIcon name="shield" size={16} />
				<span>Link Duplicate &amp; Rule Checker (bentuk_catat)</span>
			</div>

			{#if isBusy}
				<span class="cyber-badge">Scanning links...</span>
			{:else if audit}
				<span
					class="cyber-badge"
					class:badge-ok={audit.duplicateRowCount === 0 && audit.checkedRows > 0}
					class:badge-warn={audit.duplicateRowCount > 0}
				>
					{audit.duplicateRowCount === 0
						? `${audit.uniqueCanonicalCount} Unik · 0 Duplikat`
						: `${audit.duplicateRowCount} Duplikat (${audit.duplicateGroupCount} link)`}
				</span>

				{#if audit.invalidRuleCount > 0}
					<span class="cyber-badge badge-danger">{audit.invalidRuleCount} Aturan Invalid</span>
				{/if}

				{#if audit.mismatchBentukCatatCount > 0}
					<span class="cyber-badge badge-warn">{audit.mismatchBentukCatatCount} Mismatch bentuk_catat</span>
				{/if}
			{/if}
		</div>

		<div class="header-actions">
			{#if canDeduplicate && audit && audit.duplicateRowCount > 0 && onDeduplicate}
				<button
					type="button"
					class="cyber-btn cyber-btn-primary btn-compact"
					disabled={isDeduplicating || isBusy}
					onclick={onDeduplicate}
					title="Simpan kemunculan pertama per bentuk_catat dan hapus entri duplikat berikutnya"
				>
					<CyberIcon name="layers" size={13} />
					<span>
						{isDeduplicating
							? 'Menghapus Duplikat...'
							: `Hapus ${audit.duplicateRowCount} Duplikat`}
					</span>
				</button>
			{/if}

			<button
				type="button"
				class="cyber-btn cyber-btn-ghost btn-compact"
				onclick={() => (expanded = !expanded)}
			>
				{expanded ? 'Collapse Audit' : 'Inspect Links & Test'}
			</button>
		</div>
	</header>

	{#if expanded}
		<div class="audit-body">
			{#if audit}
				<div class="audit-stat-grid">
					<div class="audit-tile">
						<span class="tile-label">Link Diperiksa</span>
						<span class="tile-val display-font">{audit.checkedRows}</span>
						<span class="tile-sub mono">dari {audit.totalRows} baris</span>
					</div>
					<div class="audit-tile">
						<span class="tile-label">Unik (bentuk_catat)</span>
						<span class="tile-val display-font val-ok">{audit.uniqueCanonicalCount}</span>
						<span class="tile-sub mono">pemegang pertama</span>
					</div>
					<div class="audit-tile">
						<span class="tile-label">Duplikat Link</span>
						<span
							class="tile-val display-font"
							class:val-warn={audit.duplicateRowCount > 0}
							class:val-ok={audit.duplicateRowCount === 0}
						>
							{audit.duplicateRowCount}
						</span>
						<span class="tile-sub mono">{audit.duplicateGroupCount} grup sama</span>
					</div>
					<div class="audit-tile">
						<span class="tile-label">Validasi Aturan</span>
						<span
							class="tile-val display-font"
							class:val-err={audit.invalidRuleCount > 0}
							class:val-ok={audit.invalidRuleCount === 0}
						>
							{audit.invalidRuleCount}
						</span>
						<span class="tile-sub mono">{audit.missingSchemeCount} tanpa http(s)://</span>
					</div>
				</div>
			{/if}

			<!-- Interactive Competition Canonicalizer & Duplicate Tester -->
			<div class="tester-card">
				<div class="tester-head">
					<span class="tester-title">Coba Sendiri: Tulis Link, Lihat Bentuk yang Dicatat</span>
					<div class="tester-samples">
						{#each TEST_SAMPLES as sample (sample)}
							<button
								type="button"
								class="sample-pill mono"
								onclick={() => (candidateInput = sample)}
							>
								{sample}
							</button>
						{/each}
					</div>
				</div>

				<div class="tester-input-row">
					<input
						type="text"
						class="cyber-input tester-input mono"
						bind:value={candidateInput}
						placeholder="Contoh: https://www.TokoBudi.id/ atau tokobudi.id/produk"
						aria-label="Tulis link untuk melihat bentuk catat dan cek duplikat"
					/>
					<span class="char-counter mono" class:over-limit={candidateValidation.charLength > 300}>
						{candidateValidation.charLength}/300
					</span>
				</div>

				{#if candidateInput.trim()}
					<div class="tester-result-row">
						<div class="canon-box">
							<span class="canon-label">Bentuk yang dicatat:</span>
							<code class="canon-val mono">{candidateValidation.canonical || '—'}</code>
						</div>

						<div class="rule-badges">
							{#if candidateValidation.validForSubmit}
								<span class="rule-pill rule-ok">SAH UNTUK SUBMIT</span>
							{:else if candidateValidation.structurallyValid}
								<span class="rule-pill rule-warn">PERLU http:// ATAU https://</span>
							{:else}
								<span class="rule-pill rule-err">
									INVALID: {candidateValidation.reasons.join(' · ')}
								</span>
							{/if}

							{#if audit}
								{#if checkingClaim}
									<span class="rule-pill">Mengecek dataset...</span>
								{:else if datasetClaim?.found}
									<span class="rule-pill rule-err">
										DUPLIKAT · Dipegang Baris #{datasetClaim.firstRow} ({datasetClaim.firstRaw})
									</span>
									{#if onJumpToLine && datasetClaim.firstLine}
										<button
											type="button"
											class="jump-btn mono"
											onclick={() => onJumpToLine(datasetClaim!.firstLine!)}
										>
											Ln {datasetClaim.firstLine}
										</button>
									{/if}
								{:else if candidateValidation.canonical}
									<span class="rule-pill rule-ok">UNIK DI DATASET INI</span>
								{/if}
							{/if}
						</div>
					</div>
				{/if}
			</div>

			{#if audit}
				<div class="audit-controls">
					<label class="ctrl-field">
						<span class="ctrl-label">Kolom Link:</span>
						<select
							class="cyber-select mono"
							value={selectedColumn}
							onchange={handleColumnChange}
							aria-label="Pilih kolom link untuk diaudit"
						>
							<option value="auto">
								Auto ({audit.detectedLinkColumns.slice(0, 3).join(' -> ') || 'none'})
							</option>
							{#each audit.detectedLinkColumns as col (col)}
								<option value={col}>{col}</option>
							{/each}
						</select>
					</label>

					<label class="ctrl-check">
						<input
							type="checkbox"
							class="cyber-checkbox"
							checked={respectRejectedStatus}
							onchange={handleRejectedToggle}
						/>
						<span>Abaikan status <code>Ditolak</code> ({audit.rejectedStatusSkippedCount})</span>
					</label>

					<div class="audit-search-wrap">
						<CyberIcon name="search" size={13} />
						<input
							type="search"
							class="cyber-input audit-search mono"
							bind:value={filterQuery}
							placeholder="Filter link / bentuk_catat..."
							aria-label="Filter hasil audit link"
						/>
					</div>
				</div>

				<div class="audit-tabs" role="tablist">
					<button
						type="button"
						role="tab"
						aria-selected={activeTab === 'duplicates'}
						class="atab"
						class:active={activeTab === 'duplicates'}
						onclick={() => (activeTab = 'duplicates')}
					>
						Duplikat ({audit.duplicateGroupCount})
					</button>
					<button
						type="button"
						role="tab"
						aria-selected={activeTab === 'invalid'}
						class="atab"
						class:active={activeTab === 'invalid'}
						onclick={() => (activeTab = 'invalid')}
					>
						Aturan Invalid ({audit.invalidRuleCount})
					</button>
					<button
						type="button"
						role="tab"
						aria-selected={activeTab === 'mismatch'}
						class="atab"
						class:active={activeTab === 'mismatch'}
						onclick={() => (activeTab = 'mismatch')}
					>
						Mismatch bentuk_catat ({audit.mismatchBentukCatatCount})
					</button>
				</div>

				<div class="audit-list">
					{#if activeTab === 'duplicates'}
						{#if filteredDuplicateGroups.length === 0}
							<div class="empty-msg mono">
								{audit.checkedRows === 0
									? 'Tidak ada kolom link yang terdeteksi pada dataset ini.'
									: 'Tidak ada link duplikat ditemukan berdasarkan bentuk_catat.'}
							</div>
						{:else}
							{#each filteredDuplicateGroups.slice(pageStart, pageEnd) as grp (grp.canonical)}
								<div class="dup-card">
									<div class="dup-head">
										<code class="dup-canon mono">{grp.canonical}</code>
										<span class="dup-count mono">
											{grp.totalCount}x tercatat · {grp.totalCount - 1} duplikat
										</span>
									</div>
									<div class="dup-row first-claim mono">
										<span class="claim-tag tag-first">PEMEGANG #{grp.firstRow}</span>
										<span class="claim-url">{grp.firstRaw}</span>
										{#if onJumpToLine}
											<button
												type="button"
												class="jump-btn"
												onclick={() => onJumpToLine(grp.firstLine)}
											>
												Ln {grp.firstLine}
											</button>
										{/if}
									</div>
									{#each grp.duplicateRows as dup (`${dup.row}-${dup.raw}`)}
										<div class="dup-row dup-claim mono">
											<span class="claim-tag tag-dup">DUPLIKAT #{dup.row}</span>
											<span class="claim-url">{dup.raw}</span>
											<span class="src-col">[{dup.sourceField}]</span>
											{#if onJumpToLine}
												<button
													type="button"
													class="jump-btn"
													onclick={() => onJumpToLine(dup.line)}
												>
													Ln {dup.line}
												</button>
											{/if}
										</div>
									{/each}
									{#if grp.truncatedDuplicatesCount > 0}
										<div class="dup-more mono">
											... +{grp.truncatedDuplicatesCount} kemunculan duplikat lainnya
										</div>
									{/if}
								</div>
							{/each}
						{/if}
					{:else if activeTab === 'invalid'}
						{#if filteredInvalidSamples.length === 0}
							<div class="empty-msg mono">
								Semua link yang diperiksa lolos aturan panjang &lt;= 300 karakter, tanpa port, tanpa user:pass, bukan IP/localhost.
							</div>
						{:else}
							{#each filteredInvalidSamples.slice(pageStart, pageEnd) as item (`${item.row}-${item.raw}`)}
								<div class="dup-card">
									<div class="dup-head">
										<span class="claim-tag tag-dup mono">BARIS #{item.row}</span>
										<code class="dup-canon mono">{item.raw}</code>
										{#if onJumpToLine}
											<button
												type="button"
												class="jump-btn mono"
												onclick={() => onJumpToLine(item.line)}
											>
												Ln {item.line}
											</button>
										{/if}
									</div>
									<div class="invalid-reasons mono">{item.reasons.join(' · ')}</div>
								</div>
							{/each}
						{/if}
					{:else}
						{#if filteredMismatchSamples.length === 0}
							<div class="empty-msg mono">
								Tidak ada ketidakcocokan antara link dan kolom bentuk_catat.
							</div>
						{:else}
							{#each filteredMismatchSamples.slice(pageStart, pageEnd) as m (`${m.row}-${m.link}`)}
								<div class="dup-card">
									<div class="dup-head mono">
										<span class="claim-tag tag-dup">BARIS #{m.row}</span>
										<span class="claim-url">{m.link}</span>
										{#if onJumpToLine}
											<button
												type="button"
												class="jump-btn"
												onclick={() => onJumpToLine(m.line)}
											>
												Ln {m.line}
											</button>
										{/if}
									</div>
									<div class="mismatch-diff mono">
										Tercatat: <code>{m.actualBentukCatat}</code> -&gt; Seharusnya: <code>{m.expectedCanonical}</code>
									</div>
								</div>
							{/each}
						{/if}
					{/if}
				</div>

				{#if activeTotalItems > ITEMS_PER_VIEW_PAGE}
					<div class="view-pager mono">
						<span>
							Showing {pageStart + 1}–{Math.min(pageEnd, activeTotalItems)} of {activeTotalItems}
						</span>
						<div class="pager-btns">
							<button
								type="button"
								class="jump-btn"
								disabled={clampedViewPage <= 0}
								onclick={() => (viewPage = Math.max(0, clampedViewPage - 1))}
							>
								Prev
							</button>
							<span>{clampedViewPage + 1} / {totalViewPages}</span>
							<button
								type="button"
								class="jump-btn"
								disabled={clampedViewPage >= totalViewPages - 1}
								onclick={() => (viewPage = Math.min(totalViewPages - 1, clampedViewPage + 1))}
							>
								Next
							</button>
						</div>
					</div>
				{/if}
			{/if}
		</div>
	{/if}
</section>

<style>
	.audit-header {
		flex-wrap: wrap;
	}

	.header-left,
	.header-actions {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.45rem;
	}

	.btn-compact {
		padding: 0.3rem 0.62rem;
		font-size: 0.72rem;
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

	.audit-body {
		padding: 0.9rem 1rem;
		display: flex;
		flex-direction: column;
		gap: 0.85rem;
	}

	.audit-stat-grid {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 0.6rem;
	}

	.audit-tile {
		display: flex;
		flex-direction: column;
		gap: 0.14rem;
		padding: 0.58rem 0.72rem;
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
		font-size: 1.05rem;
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

	.tile-sub {
		font-size: 0.66rem;
		color: var(--text-muted);
	}

	.tester-card {
		display: flex;
		flex-direction: column;
		gap: 0.55rem;
		padding: 0.72rem 0.85rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subheader);
		border: 1px solid var(--border-dim);
	}

	.tester-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.45rem;
	}

	.tester-title {
		font-size: 0.76rem;
		font-weight: 700;
		color: var(--text-heading);
	}

	.tester-samples {
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem;
	}

	.sample-pill {
		padding: 0.14rem 0.45rem;
		border-radius: 6px;
		border: 1px solid var(--border-dim);
		background: var(--btn-bg);
		color: var(--text-secondary);
		font-size: 0.66rem;
		cursor: pointer;
	}

	.sample-pill:hover {
		border-color: var(--cyber-sky);
		color: var(--cyber-cyan);
	}

	.tester-input-row {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}

	.tester-input {
		flex: 1;
		padding: 0.42rem 0.65rem;
		font-size: 0.78rem;
	}

	.char-counter {
		font-size: 0.7rem;
		color: var(--text-muted);
		white-space: nowrap;
	}

	.char-counter.over-limit {
		color: var(--status-danger);
		font-weight: 700;
	}

	.tester-result-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.canon-box {
		display: inline-flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.4rem;
		font-size: 0.74rem;
	}

	.canon-label {
		color: var(--text-secondary);
		font-weight: 600;
	}

	.canon-val {
		padding: 0.16rem 0.5rem;
		border-radius: 6px;
		background: rgba(14, 165, 233, 0.12);
		border: 1px solid rgba(56, 189, 248, 0.35);
		color: var(--cyber-cyan);
		font-weight: 700;
	}

	.rule-badges {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.35rem;
	}

	.rule-pill {
		padding: 0.16rem 0.5rem;
		border-radius: 999px;
		font-size: 0.66rem;
		font-weight: 700;
		border: 1px solid var(--border-dim);
		color: var(--text-secondary);
	}

	.rule-ok {
		color: var(--status-ok);
		border-color: rgba(16, 185, 129, 0.4);
		background: rgba(16, 185, 129, 0.1);
	}

	.rule-warn {
		color: #f59e0b;
		border-color: rgba(245, 158, 11, 0.4);
		background: rgba(245, 158, 11, 0.1);
	}

	.rule-err {
		color: var(--status-danger);
		border-color: rgba(239, 68, 68, 0.4);
		background: rgba(239, 68, 68, 0.1);
	}

	.audit-controls {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.55rem 0.85rem;
	}

	.ctrl-field {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.72rem;
		color: var(--text-secondary);
		font-weight: 600;
	}

	.cyber-select {
		padding: 0.28rem 0.5rem;
		border-radius: 6px;
		border: 1px solid var(--border-dim);
		background: var(--bg-input);
		color: var(--text-primary);
		font-size: 0.71rem;
	}

	.ctrl-check {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.72rem;
		color: var(--text-secondary);
		cursor: pointer;
	}

	.audit-search-wrap {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		flex: 1 1 200px;
		max-width: 300px;
		color: var(--text-muted);
	}

	.audit-search {
		width: 100%;
		padding: 0.28rem 0.55rem;
		font-size: 0.72rem;
	}

	.audit-tabs {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		border-bottom: 1px solid var(--border-subtle);
		padding-bottom: 0.5rem;
	}

	.atab {
		padding: 0.28rem 0.65rem;
		border-radius: 6px;
		border: 1px solid var(--border-dim);
		background: var(--btn-bg);
		color: var(--text-secondary);
		font-size: 0.72rem;
		font-weight: 600;
		cursor: pointer;
	}

	.atab.active {
		color: #ffffff;
		background: linear-gradient(135deg, #0284c7, #2563eb);
		border-color: transparent;
	}

	.audit-list {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		max-height: 360px;
		overflow-y: auto;
	}

	.empty-msg {
		padding: 1rem;
		text-align: center;
		font-size: 0.75rem;
		color: var(--text-muted);
		background: var(--bg-subpanel);
		border-radius: var(--radius-sm);
	}

	.dup-card {
		display: flex;
		flex-direction: column;
		gap: 0.32rem;
		padding: 0.55rem 0.72rem;
		border-radius: var(--radius-sm);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-subtle);
	}

	.dup-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.dup-canon {
		font-size: 0.76rem;
		font-weight: 700;
		color: var(--cyber-cyan);
		word-break: break-all;
	}

	.dup-count {
		font-size: 0.68rem;
		font-weight: 600;
		color: #f59e0b;
	}

	.dup-row {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.4rem;
		font-size: 0.7rem;
	}

	.claim-tag {
		padding: 0.08rem 0.36rem;
		border-radius: 4px;
		font-size: 0.62rem;
		font-weight: 700;
	}

	.tag-first {
		background: rgba(16, 185, 129, 0.14);
		color: var(--status-ok);
	}

	.tag-dup {
		background: rgba(239, 68, 68, 0.14);
		color: var(--status-danger);
	}

	.claim-url {
		color: var(--text-primary);
		word-break: break-all;
	}

	.src-col {
		color: var(--text-muted);
		font-size: 0.66rem;
	}

	.jump-btn {
		padding: 0.12rem 0.42rem;
		border-radius: 5px;
		border: 1px solid var(--border-dim);
		background: var(--btn-bg);
		color: var(--text-secondary);
		font-size: 0.64rem;
		font-weight: 600;
		cursor: pointer;
	}

	.jump-btn:hover:not(:disabled) {
		border-color: var(--cyber-sky);
		color: var(--cyber-cyan);
	}

	.jump-btn:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}

	.invalid-reasons,
	.mismatch-diff,
	.dup-more {
		font-size: 0.69rem;
		color: var(--text-secondary);
		word-break: break-all;
	}

	.view-pager {
		display: flex;
		align-items: center;
		justify-content: space-between;
		font-size: 0.7rem;
		color: var(--text-muted);
	}

	.pager-btns {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
	}

	@media (max-width: 760px) {
		.audit-stat-grid {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
</style>
