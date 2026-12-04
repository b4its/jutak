<script lang="ts">
	import { onDestroy, onMount, setContext } from 'svelte';
	import { page } from '$app/state';
	import favicon from '#lib/assets/favicon.svg';
	import '#lib/styles/cyberpunk.css';
	import CyberIcon from '#lib/components/CyberIcon.svelte';
	import CyberToastStack, {
		type ToastItem,
		type ToastLevel
	} from '#lib/components/CyberToastStack.svelte';
	import { formatTimestamp } from '#lib/utils/attackHelpers.ts';
	import type { LayoutProps } from './$types';

	type ThemeMode = 'dark' | 'light';

	interface PushToastInput {
		level?: ToastLevel;
		title: string;
		message: string;
		durationMs?: number;
	}

	let { children }: LayoutProps = $props();

	let currentPath = $derived(page.url.pathname);
	let theme: ThemeMode = $state('dark');
	let toasts: ToastItem[] = $state([]);
	const toastTimers = new Map<string, ReturnType<typeof setTimeout>>();

	function dismissToast(id: string) {
		const timer = toastTimers.get(id);
		if (timer) {
			clearTimeout(timer);
			toastTimers.delete(id);
		}
		toasts = toasts.filter((t) => t.id !== id);
	}

	function pushToast(input: PushToastInput) {
		const id = `toast-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
		const durationMs = input.durationMs ?? 4200;
		const item: ToastItem = {
			id,
			level: input.level ?? 'info',
			title: input.title,
			message: input.message,
			time: formatTimestamp(),
			durationMs
		};

		// Keep at most 5 visible alerts cleanly stacked
		const next = [...toasts, item];
		if (next.length > 5) {
			const dropped = next.shift();
			if (dropped) {
				const oldTimer = toastTimers.get(dropped.id);
				if (oldTimer) {
					clearTimeout(oldTimer);
					toastTimers.delete(dropped.id);
				}
			}
		}
		toasts = next;

		if (durationMs > 0 && typeof setTimeout !== 'undefined') {
			const timer = setTimeout(() => {
				dismissToast(id);
			}, durationMs);
			toastTimers.set(id, timer);
		}
	}

	function applyTheme(next: ThemeMode) {
		theme = next;
		if (typeof document !== 'undefined') {
			document.documentElement.setAttribute('data-theme', next);
		}
		try {
			localStorage.setItem('jutak-theme', next);
		} catch {
			// Ignore storage restrictions
		}
	}

	function toggleTheme() {
		const next = theme === 'dark' ? 'light' : 'dark';
		applyTheme(next);
		pushToast({
			level: 'info',
			title: 'THEME UPDATED',
			message: `Switched to ${next === 'dark' ? 'Cyber Dark' : 'Arctic Light'} mode.`,
			durationMs: 2600
		});
	}

	setContext('jutak-theme', {
		get current() {
			return theme;
		},
		toggle: toggleTheme
	});

	setContext('jutak-toast', {
		push: pushToast,
		dismiss: dismissToast
	});

	onMount(() => {
		const attr = document.documentElement.getAttribute('data-theme');
		if (attr === 'light' || attr === 'dark') {
			theme = attr;
		}
	});

	onDestroy(() => {
		for (const timer of toastTimers.values()) {
			clearTimeout(timer);
		}
		toastTimers.clear();
	});
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
	<link rel="preconnect" href="https://fonts.googleapis.com" />
	<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin="anonymous" />
	<link
		href="https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@400;500;600;700&family=Oswald:wght@400;500;600;700&display=swap"
		rel="stylesheet"
	/>
</svelte:head>

<div class="cyber-backdrop">
	<div class="cyber-shell">
		<header class="top-nav">
			<div class="nav-inner">
				<a href="/" class="brand">
					<span class="brand-icon">
						<CyberIcon name="terminal" size={16} />
					</span>
					<span class="brand-text mono">
						<strong>JUTAK</strong><span class="brand-sep">//</span><span class="brand-sub">CYBER_TERM</span>
					</span>
				</a>

				<nav class="nav-links mono" aria-label="Primary navigation">
					<a href="/" class="nav-link" class:active={currentPath === '/'}>
						<span class="nav-prefix">~/</span>
						<span>HOME</span>
					</a>
					<a
						href="/attack"
						class="nav-link nav-link-attack"
						class:active={currentPath.startsWith('/attack')}
					>
						<span class="nav-dot" aria-hidden="true"></span>
						<span>/ATTACK</span>
					</a>
				</nav>

				<div class="nav-right">
					<button
						type="button"
						class="theme-toggle mono"
						onclick={toggleTheme}
						aria-label={theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme'}
						title={theme === 'dark' ? 'Switch to Cyber Light mode' : 'Switch to Cyber Dark mode'}
					>
						<CyberIcon name={theme === 'dark' ? 'sun' : 'moon'} size={14} />
						<span class="theme-label">{theme === 'dark' ? 'LIGHT' : 'DARK'}</span>
					</button>

					<div class="nav-status mono" aria-label="System status">
						<span class="status-pulse" aria-hidden="true"></span>
						<span>NODE:ONLINE</span>
					</div>
				</div>
			</div>
		</header>

		<main class="main-container">
			{@render children()}
		</main>
	</div>
</div>

<CyberToastStack {toasts} onDismiss={dismissToast} />

<style>
	.top-nav {
		position: sticky;
		top: 0;
		z-index: 40;
		background: var(--bg-nav);
		backdrop-filter: blur(14px);
		-webkit-backdrop-filter: blur(14px);
		border-bottom: 1px solid var(--border-dim);
		box-shadow: var(--shadow-nav);
	}

	.nav-inner {
		max-width: 1520px;
		margin: 0 auto;
		padding: 0.62rem 1.25rem;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.75rem;
	}

	.brand {
		display: inline-flex;
		align-items: center;
		gap: 0.6rem;
		text-decoration: none;
		color: var(--text-primary);
		flex-shrink: 0;
	}

	.brand-icon {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 32px;
		height: 32px;
		border-radius: 8px;
		color: var(--cyber-cyan);
		background: var(--badge-cyan-bg);
		border: 1px solid var(--badge-cyan-border);
		box-shadow: var(--shadow-glow);
	}

	.brand-text {
		font-size: 0.9rem;
		letter-spacing: 0.08em;
	}

	.brand-sep {
		color: var(--cyber-cyan);
		margin: 0 0.28rem;
	}

	.brand-sub {
		color: var(--text-secondary);
		font-size: 0.78rem;
	}

	.nav-links {
		display: flex;
		align-items: center;
		gap: 0.45rem;
	}

	.nav-link {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		padding: 0.36rem 0.78rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border-dim);
		background: var(--btn-bg);
		color: var(--text-secondary);
		font-size: 0.75rem;
		font-weight: 600;
		letter-spacing: 0.06em;
		text-decoration: none;
		transition: all 140ms ease;
		white-space: nowrap;
	}

	.nav-link:hover {
		border-color: var(--cyber-sky);
		color: var(--text-heading);
		background: var(--btn-hover-bg);
	}

	.nav-link.active {
		border-color: var(--cyber-cyan);
		color: #ffffff;
		background: linear-gradient(135deg, #0284c7, #2563eb);
		box-shadow: var(--shadow-glow);
	}

	.nav-link.active .nav-prefix,
	.nav-link.active .nav-dot {
		color: #e0f2fe;
	}

	.nav-prefix {
		color: var(--cyber-cyan);
	}

	.nav-dot {
		width: 7px;
		height: 7px;
		border-radius: 999px;
		background: var(--cyber-cyan);
		box-shadow: 0 0 8px var(--cyber-cyan);
	}

	.nav-link.active .nav-dot {
		background: #e0f2fe;
		box-shadow: 0 0 8px #ffffff;
	}

	.nav-right {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		flex-shrink: 0;
	}

	.theme-toggle {
		display: inline-flex;
		align-items: center;
		gap: 0.38rem;
		padding: 0.34rem 0.68rem;
		border-radius: 999px;
		border: 1px solid var(--border-mid);
		background: var(--btn-bg);
		color: var(--cyber-cyan);
		font-size: 0.71rem;
		font-weight: 600;
		letter-spacing: 0.05em;
		cursor: pointer;
		transition: all 140ms ease;
		white-space: nowrap;
	}

	.theme-toggle:hover {
		border-color: var(--cyber-cyan);
		background: var(--btn-hover-bg);
		box-shadow: var(--shadow-glow);
	}

	.nav-status {
		display: inline-flex;
		align-items: center;
		gap: 0.45rem;
		padding: 0.28rem 0.65rem;
		border-radius: 999px;
		border: 1px solid var(--badge-cyan-border);
		background: var(--badge-cyan-bg);
		font-size: 0.7rem;
		color: var(--badge-cyan-text);
		letter-spacing: 0.06em;
	}

	.status-pulse {
		width: 8px;
		height: 8px;
		border-radius: 999px;
		background: var(--status-ok);
		box-shadow: 0 0 10px var(--status-ok);
	}

	.main-container {
		max-width: 1520px;
		margin: 0 auto;
		padding: 1.25rem;
	}

	@media (max-width: 820px) {
		.nav-status {
			display: none;
		}
		.brand-sep,
		.brand-sub {
			display: none;
		}
	}

	@media (max-width: 640px) {
		.nav-inner {
			padding: 0.5rem 0.75rem;
			gap: 0.45rem;
		}
		.brand-text {
			font-size: 0.82rem;
		}
		.nav-links {
			gap: 0.32rem;
		}
		.nav-link {
			padding: 0.3rem 0.52rem;
			font-size: 0.69rem;
		}
		.theme-toggle {
			padding: 0.3rem 0.52rem;
			font-size: 0.68rem;
		}
		.main-container {
			padding: 0.75rem;
		}
	}

	@media (max-width: 430px) {
		.theme-label {
			display: none;
		}
	}

	@media (max-width: 350px) {
		.brand-text {
			display: none;
		}
	}
</style>
