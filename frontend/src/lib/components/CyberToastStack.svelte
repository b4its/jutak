<script lang="ts">
	import CyberIcon from '#lib/components/CyberIcon.svelte';

	export type ToastLevel = 'success' | 'info' | 'warning' | 'error';

	export interface ToastItem {
		id: string;
		level: ToastLevel;
		title: string;
		message: string;
		time: string;
		durationMs: number;
	}

	interface Props {
		toasts: ToastItem[];
		onDismiss: (id: string) => void;
	}

	let { toasts, onDismiss }: Props = $props();

	function iconForLevel(level: ToastLevel): 'check' | 'info' | 'alert' {
		if (level === 'success') return 'check';
		if (level === 'warning' || level === 'error') return 'alert';
		return 'info';
	}
</script>

{#if toasts.length > 0}
	<aside class="toast-viewport" aria-label="System notifications" aria-live="polite">
		{#each toasts as toast (toast.id)}
			<div
				class="cyber-toast"
				class:toast-success={toast.level === 'success'}
				class:toast-info={toast.level === 'info'}
				class:toast-warning={toast.level === 'warning'}
				class:toast-error={toast.level === 'error'}
				role={toast.level === 'error' || toast.level === 'warning' ? 'alert' : 'status'}
			>
				<div class="toast-accent" aria-hidden="true"></div>

				<div class="toast-icon" aria-hidden="true">
					<CyberIcon name={iconForLevel(toast.level)} size={16} />
				</div>

				<div class="toast-content">
					<div class="toast-top">
						<span class="toast-title mono">{toast.title}</span>
						<span class="toast-time mono">{toast.time}</span>
					</div>
					<p class="toast-msg">{toast.message}</p>
				</div>

				<button
					type="button"
					class="toast-close"
					onclick={() => onDismiss(toast.id)}
					aria-label={`Dismiss ${toast.title} notification`}
					title="Dismiss notification"
				>
					<CyberIcon name="x" size={14} />
				</button>

				{#if toast.durationMs > 0}
					<div
						class="toast-progress"
						style={`animation-duration: ${toast.durationMs}ms;`}
						aria-hidden="true"
					></div>
				{/if}
			</div>
		{/each}
	</aside>
{/if}

<style>
	.toast-viewport {
		position: fixed;
		top: 64px;
		right: 16px;
		z-index: 90;
		width: min(390px, calc(100vw - 24px));
		display: flex;
		flex-direction: column;
		gap: 0.55rem;
		pointer-events: none;
	}

	.cyber-toast {
		position: relative;
		overflow: hidden;
		pointer-events: auto;
		display: flex;
		align-items: flex-start;
		gap: 0.68rem;
		padding: 0.75rem 0.82rem 0.82rem 0.92rem;
		border-radius: var(--radius-md);
		background: var(--bg-toast, var(--bg-panel));
		border: 1px solid var(--border-mid);
		box-shadow: 0 12px 32px rgba(2, 6, 23, 0.24), var(--shadow-panel);
		backdrop-filter: blur(14px);
		-webkit-backdrop-filter: blur(14px);
		animation: toast-slide-in 190ms cubic-bezier(0.22, 1, 0.36, 1);
	}

	.toast-accent {
		position: absolute;
		top: 0;
		bottom: 0;
		left: 0;
		width: 4px;
		background: var(--cyber-cyan);
	}

	.toast-icon {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 28px;
		height: 28px;
		border-radius: 7px;
		flex-shrink: 0;
		background: var(--badge-cyan-bg);
		border: 1px solid var(--badge-cyan-border);
		color: var(--cyber-cyan);
		margin-top: 1px;
	}

	.toast-success {
		border-color: var(--badge-cyan-border);
	}
	.toast-success .toast-accent {
		background: var(--status-ok);
	}

	.toast-info {
		border-color: var(--border-mid);
	}
	.toast-info .toast-accent {
		background: var(--cyber-sky);
	}
	.toast-info .toast-icon {
		background: var(--badge-bg);
		border-color: var(--badge-border);
		color: var(--cyber-sky);
	}

	.toast-warning {
		border-color: var(--notice-border);
	}
	.toast-warning .toast-accent {
		background: var(--status-warn);
	}
	.toast-warning .toast-icon {
		background: var(--notice-bg);
		border-color: var(--notice-border);
		color: var(--status-warn);
	}

	.toast-error {
		border-color: var(--btn-danger-border);
	}
	.toast-error .toast-accent {
		background: var(--status-danger);
	}
	.toast-error .toast-icon {
		background: var(--btn-danger-bg);
		border-color: var(--btn-danger-border);
		color: var(--status-danger);
	}

	.toast-content {
		flex: 1;
		min-width: 0;
	}

	.toast-top {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.45rem;
		margin-bottom: 0.14rem;
	}

	.toast-title {
		font-size: 0.72rem;
		font-weight: 700;
		letter-spacing: 0.06em;
		color: var(--text-heading);
	}

	.toast-time {
		font-size: 0.63rem;
		color: var(--text-muted);
		flex-shrink: 0;
	}

	.toast-msg {
		margin: 0;
		font-family: var(--font-sans);
		font-size: 0.8rem;
		line-height: 1.42;
		color: var(--text-secondary);
		word-break: break-word;
	}

	.toast-close {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 24px;
		height: 24px;
		border-radius: 5px;
		border: 1px solid transparent;
		background: transparent;
		color: var(--text-muted);
		cursor: pointer;
		flex-shrink: 0;
		transition: color 120ms ease, background-color 120ms ease, border-color 120ms ease;
	}

	.toast-close:hover {
		color: var(--text-heading);
		background: var(--bg-hover);
		border-color: var(--border-dim);
	}

	.toast-progress {
		position: absolute;
		left: 0;
		bottom: 0;
		height: 2px;
		width: 100%;
		background: linear-gradient(90deg, var(--cyber-blue), var(--cyber-cyan));
		transform-origin: left center;
		animation-name: toast-shrink;
		animation-timing-function: linear;
		animation-fill-mode: forwards;
	}

	.toast-warning .toast-progress {
		background: var(--status-warn);
	}

	.toast-error .toast-progress {
		background: var(--status-danger);
	}

	@keyframes toast-slide-in {
		from {
			opacity: 0;
			transform: translateX(18px) scale(0.98);
		}
		to {
			opacity: 1;
			transform: translateX(0) scale(1);
		}
	}

	@keyframes toast-shrink {
		from {
			transform: scaleX(1);
		}
		to {
			transform: scaleX(0);
		}
	}

	@media (max-width: 520px) {
		.toast-viewport {
			top: 60px;
			right: 12px;
			left: 12px;
			width: auto;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.cyber-toast {
			animation: none;
		}
	}
</style>
