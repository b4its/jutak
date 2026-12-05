<script lang="ts">
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import { formatBytes } from '#lib/utils/attackHelpers.ts';

	interface Props {
		mode: 'loading' | 'partial' | 'error';
		percent?: number;
		indeterminate?: boolean;
		title: string;
		detail?: string;
		loadedBytes?: number;
		totalBytes?: number;
		loadedRecords?: number;
		totalRecords?: number;
		primaryActionLabel?: string;
		primaryActionDisabled?: boolean;
		onPrimaryAction?: () => void;
		cancelActionLabel?: string;
		onCancelAction?: () => void;
		downloadHref?: string;
		downloadFilename?: string;
	}

	let {
		mode,
		percent = 0,
		indeterminate = false,
		title,
		detail,
		loadedBytes,
		totalBytes,
		loadedRecords,
		totalRecords,
		primaryActionLabel,
		primaryActionDisabled = false,
		onPrimaryAction,
		cancelActionLabel,
		onCancelAction,
		downloadHref,
		downloadFilename
	}: Props = $props();

	let clampedPct = $derived(
		indeterminate ? 100 : Math.max(0, Math.min(100, Math.round(percent)))
	);

	let metricsText = $derived.by(() => {
		const parts: string[] = [];
		if (
			loadedBytes !== undefined &&
			totalBytes !== undefined &&
			totalBytes > 0
		) {
			parts.push(`${formatBytes(loadedBytes)} / ${formatBytes(totalBytes)}`);
		}
		if (loadedRecords !== undefined && loadedRecords > 0) {
			if (totalRecords !== undefined && totalRecords > 0) {
				parts.push(`${loadedRecords} / ${totalRecords} rec`);
			} else {
				parts.push(`${loadedRecords} rec`);
			}
		}
		if (!indeterminate) {
			parts.push(`${clampedPct}%`);
		}
		return parts.join(' · ');
	});
</script>

<div
	class="preview-progress-banner mono"
	class:is-loading={mode === 'loading'}
	class:is-partial={mode === 'partial'}
	class:is-error={mode === 'error'}
	role={mode === 'error' ? 'alert' : 'status'}
	aria-live="polite"
>
	<div class="pp-top">
		<div class="pp-copy">
			<CyberIcon
				name={mode === 'error' ? 'alert' : mode === 'partial' ? 'info' : 'layers'}
				size={14}
			/>
			<div class="pp-text">
				<span class="pp-title">{title}</span>
				{#if detail}
					<span class="pp-detail">{detail}</span>
				{/if}
			</div>
		</div>

		<div class="pp-right">
			{#if metricsText}
				<span class="pp-metrics">{metricsText}</span>
			{/if}

			<div class="pp-actions">
				{#if primaryActionLabel && onPrimaryAction}
					<button
						type="button"
						class="cyber-btn btn-compact"
						disabled={primaryActionDisabled}
						onclick={onPrimaryAction}
					>
						<CyberIcon name="refresh" size={12} />
						<span>{primaryActionLabel}</span>
					</button>
				{/if}

				{#if cancelActionLabel && onCancelAction}
					<button
						type="button"
						class="cyber-btn cyber-btn-danger btn-compact"
						onclick={onCancelAction}
					>
						<CyberIcon name="x" size={12} />
						<span>{cancelActionLabel}</span>
					</button>
				{/if}

				{#if downloadHref}
					<a
						href={downloadHref}
						download={downloadFilename}
						class="cyber-btn cyber-btn-primary btn-compact"
					>
						<CyberIcon name="download" size={12} />
						<span>Download Complete</span>
					</a>
				{/if}
			</div>
		</div>
	</div>

	<div
		class="pp-track"
		role="progressbar"
		aria-valuemin={0}
		aria-valuemax={100}
		aria-valuenow={indeterminate ? undefined : clampedPct}
		aria-label={title}
	>
		<div
			class="pp-fill"
			class:pp-fill-loading={mode === 'loading'}
			class:pp-fill-partial={mode === 'partial'}
			class:pp-fill-error={mode === 'error'}
			class:pp-fill-indeterminate={indeterminate}
			style={`width: ${indeterminate ? 42 : Math.max(mode === 'partial' || mode === 'error' ? 3 : 2, clampedPct)}%`}
		></div>
	</div>
</div>

<style>
	.preview-progress-banner {
		display: flex;
		flex-direction: column;
		gap: 0.45rem;
		padding: 0.56rem 0.9rem;
		border-bottom: 1px solid var(--border-subtle);
		font-size: 0.71rem;
	}

	.preview-progress-banner.is-loading {
		background: var(--bg-dropzone-active);
		border-bottom-color: var(--border-mid);
		color: var(--text-primary);
	}

	.preview-progress-banner.is-partial {
		background: var(--notice-bg);
		border-bottom-color: var(--notice-border);
		color: var(--notice-text);
	}

	.preview-progress-banner.is-error {
		background: var(--btn-danger-bg);
		border-bottom-color: var(--btn-danger-border);
		color: var(--status-danger);
	}

	.pp-top {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.45rem 0.75rem;
	}

	.pp-copy {
		display: flex;
		align-items: center;
		gap: 0.48rem;
		min-width: 0;
		flex: 1 1 260px;
	}

	.pp-text {
		display: flex;
		flex-direction: column;
		gap: 0.1rem;
		min-width: 0;
	}

	.pp-title {
		font-weight: 700;
		word-break: break-word;
	}

	.pp-detail {
		font-size: 0.67rem;
		opacity: 0.88;
		word-break: break-word;
	}

	.pp-right {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.pp-metrics {
		font-size: 0.69rem;
		font-weight: 700;
		opacity: 0.95;
		white-space: nowrap;
	}

	.pp-actions {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.35rem;
	}

	.btn-compact {
		padding: 0.24rem 0.54rem;
		font-size: 0.68rem;
	}

	.pp-track {
		position: relative;
		width: 100%;
		height: 7px;
		border-radius: 999px;
		background: rgba(148, 163, 184, 0.22);
		overflow: hidden;
	}

	.pp-fill {
		height: 100%;
		border-radius: 999px;
		transition: width 140ms ease;
	}

	.pp-fill-loading {
		background: linear-gradient(90deg, #0284c7, #22d3ee, #2563eb);
		background-size: 200% 100%;
		animation: pp-shimmer 1.3s linear infinite;
	}

	.pp-fill-partial {
		background: linear-gradient(90deg, #d97706, #fbbf24);
	}

	.pp-fill-error {
		background: linear-gradient(90deg, #dc2626, #fb7185);
	}

	.pp-fill-indeterminate {
		position: absolute;
		left: 0;
		top: 0;
		animation: pp-indeterminate 1.25s ease-in-out infinite;
	}

	@keyframes pp-shimmer {
		0% {
			background-position: 200% 0;
		}
		100% {
			background-position: -200% 0;
		}
	}

	@keyframes pp-indeterminate {
		0% {
			transform: translateX(-100%);
		}
		100% {
			transform: translateX(340%);
		}
	}
</style>
