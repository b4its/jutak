<script lang="ts">
	import CyberIcon from '#lib/components/CyberIcon.svelte';

	interface Props {
		totalLoadedRows: number;
		totalFileRecords?: number;
		pageSize: number;
		currentPage: number;
		minRowsToShow?: number;
		onChangePageSize: (nextSize: number) => void;
		onChangePage: (nextPage: number) => void;
	}

	let {
		totalLoadedRows,
		totalFileRecords,
		pageSize,
		currentPage,
		minRowsToShow = 100,
		onChangePageSize,
		onChangePage
	}: Props = $props();

	let totalPages = $derived(Math.max(1, Math.ceil(totalLoadedRows / Math.max(1, pageSize))));
	let safePage = $derived(Math.min(Math.max(0, currentPage), totalPages - 1));
	let rowOffset = $derived(safePage * pageSize);
	let pageStartRow = $derived(totalLoadedRows === 0 ? 0 : rowOffset + 1);
	let pageEndRow = $derived(Math.min(totalLoadedRows, rowOffset + pageSize));
</script>

{#if totalLoadedRows > minRowsToShow}
	<div class="preview-pag-bar mono">
		<span class="pag-summary">
			Rows <strong>{pageStartRow}–{pageEndRow}</strong> of <strong>{totalLoadedRows}</strong> loaded
			{#if totalFileRecords && totalFileRecords > totalLoadedRows}
				({totalFileRecords} total in file)
			{/if}
		</span>

		<div class="pag-controls">
			<div class="page-size-pills" role="group" aria-label="Rows per preview page">
				{#each [100, 250, 500, 1000] as sizeOpt (sizeOpt)}
					<button
						type="button"
						class="pg-pill"
						class:active={pageSize === sizeOpt}
						onclick={() => onChangePageSize(sizeOpt)}
					>
						{sizeOpt}
					</button>
				{/each}
			</div>

			{#if totalPages > 1}
				<div class="page-nav-btns">
					<button
						type="button"
						class="cyber-btn cyber-btn-ghost btn-compact"
						disabled={safePage === 0}
						onclick={() => onChangePage(0)}
					>
						First
					</button>
					<button
						type="button"
						class="cyber-btn cyber-btn-ghost btn-compact"
						disabled={safePage === 0}
						onclick={() => onChangePage(Math.max(0, safePage - 1))}
					>
						<CyberIcon name="chevron-left" size={13} />
						<span>Prev</span>
					</button>
					<span class="page-indicator">{safePage + 1} / {totalPages}</span>
					<button
						type="button"
						class="cyber-btn cyber-btn-ghost btn-compact"
						disabled={safePage >= totalPages - 1}
						onclick={() => onChangePage(Math.min(totalPages - 1, safePage + 1))}
					>
						<span>Next</span>
						<CyberIcon name="chevron-right" size={13} />
					</button>
					<button
						type="button"
						class="cyber-btn cyber-btn-ghost btn-compact"
						disabled={safePage >= totalPages - 1}
						onclick={() => onChangePage(totalPages - 1)}
					>
						Last
					</button>
				</div>
			{/if}
		</div>
	</div>
{/if}

<style>
	.preview-pag-bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.45rem 0.75rem;
		padding: 0.45rem 0.95rem;
		background: var(--bg-subpanel);
		border-bottom: 1px solid var(--border-subtle);
		font-size: 0.7rem;
		color: var(--text-secondary);
	}

	.pag-controls,
	.page-nav-btns {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.32rem;
	}

	.page-size-pills {
		display: inline-flex;
		padding: 2px;
		border-radius: 6px;
		border: 1px solid var(--border-dim);
		background: var(--bg-input);
		gap: 2px;
	}

	.pg-pill {
		padding: 0.16rem 0.45rem;
		border-radius: 4px;
		border: none;
		background: transparent;
		color: var(--text-secondary);
		font-family: var(--font-mono);
		font-size: 0.67rem;
		font-weight: 600;
		cursor: pointer;
	}

	.pg-pill.active {
		background: linear-gradient(135deg, #0284c7, #2563eb);
		color: #ffffff;
	}

	.page-indicator {
		padding: 0 0.35rem;
		font-weight: 700;
		color: var(--text-heading);
	}

	.btn-compact {
		padding: 0.24rem 0.52rem;
		font-size: 0.68rem;
	}
</style>
