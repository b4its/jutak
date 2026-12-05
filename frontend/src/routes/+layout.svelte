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
		href="https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@400;500;600;700&family=Oswald:wght@500;600;700&family=Plus+Jakarta+Sans:wght@400;500;600;700&display=swap"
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
					<span class="brand-text">
						<strong class="brand-name display-font">JUTAK</strong><span class="brand-sub">Data Studio</span>
					</span>
				</a>

				<nav class="nav-links" aria-label="Primary navigation">
					<a href="/" class="nav-link" class:active={currentPath === '/'}>
						<span>Overview</span>
					</a>
					<a
						href="/preprocessing"
						class="nav-link"
						class:active={currentPath.startsWith('/preprocessing')}
					>
						<span class="nav-dot" aria-hidden="true"></span>
						<span>Preprocessing</span>
					</a>
					<a
						href="/attack"
						class="nav-link"
						class:active={currentPath.startsWith('/attack')}
					>
						<CyberIcon name="send" size={14} />
						<span>Attack</span>
					</a>
					<a
						href="/playbook"
						class="nav-link"
						class:active={currentPath.startsWith('/playbook')}
					>
						<CyberIcon name="shield" size={14} />
						<span>Playbook 303</span>
					</a>
				</nav>

				<div class="nav-right">
					<button
						type="button"
						class="theme-toggle"
						onclick={toggleTheme}
						aria-label={theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme'}
						title={theme === 'dark' ? 'Switch to Light Mode' : 'Switch to Dark Mode'}
					>
						<CyberIcon name={theme === 'dark' ? 'sun' : 'moon'} size={14} />
						<span class="theme-label">{theme === 'dark' ? 'Light' : 'Dark'}</span>
					</button>

					<div class="nav-status mono" aria-label="Accepted data formats">
						<span class="status-pulse" aria-hidden="true"></span>
						<span>CSV · JSON</span>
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
		max-width: 1480px;
		margin: 0 auto;
		padding: 0.52rem 1.25rem;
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
		color: var(--text-heading);
		flex-shrink: 0;
	}

	.brand-icon {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 32px;
		height: 32px;
		border-radius: 9px;
		color: #ffffff;
		background: linear-gradient(135deg, #0284c7, #2563eb);
		box-shadow: 0 2px 10px rgba(37, 99, 235, 0.28);
	}

	.brand-text {
		display: inline-flex;
		align-items: baseline;
		gap: 0.45rem;
	}

	.brand-name {
		font-size: 1.12rem;
		font-weight: 700;
		letter-spacing: 0.05em;
	}

	.brand-sub {
		color: var(--text-muted);
		font-size: 0.78rem;
		font-weight: 600;
	}

	.nav-links {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		padding: 3px;
		border-radius: var(--radius-md);
		background: var(--bg-subpanel);
		border: 1px solid var(--border-dim);
	}

	.nav-link {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		padding: 0.34rem 0.85rem;
		border-radius: 8px;
		border: 1px solid transparent;
		background: transparent;
		color: var(--text-secondary);
		font-size: 0.82rem;
		font-weight: 600;
		text-decoration: none;
		transition: all 140ms ease;
		white-space: nowrap;
	}

	.nav-link:hover {
		color: var(--text-heading);
		background: var(--bg-hover);
	}

	.nav-link.active {
		color: #ffffff;
		background: linear-gradient(135deg, #0284c7, #2563eb);
		box-shadow: 0 2px 10px rgba(37, 99, 235, 0.25);
	}

	.nav-dot {
		width: 7px;
		height: 7px;
		border-radius: 999px;
		background: var(--cyber-cyan);
	}

	.nav-link.active .nav-dot {
		background: #ffffff;
	}

	.nav-right {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		flex-shrink: 0;
	}

	.theme-toggle {
		display: inline-flex;
		align-items: center;
		gap: 0.38rem;
		padding: 0.36rem 0.75rem;
		border-radius: 999px;
		border: 1px solid var(--border-mid);
		background: var(--btn-bg);
		color: var(--text-primary);
		font-size: 0.78rem;
		font-weight: 600;
		cursor: pointer;
		transition: all 140ms ease;
		white-space: nowrap;
	}

	.theme-toggle:hover {
		border-color: var(--cyber-sky);
		background: var(--btn-hover-bg);
		color: var(--text-heading);
	}

	.nav-status {
		display: inline-flex;
		align-items: center;
		gap: 0.42rem;
		padding: 0.3rem 0.68rem;
		border-radius: 999px;
		border: 1px solid var(--csv-border);
		background: var(--csv-bg);
		font-size: 0.71rem;
		font-weight: 600;
		color: var(--csv-accent);
	}

	.status-pulse {
		width: 7px;
		height: 7px;
		border-radius: 999px;
		background: var(--status-ok);
	}

	.main-container {
		max-width: 1480px;
		margin: 0 auto;
		padding: 0.95rem 1.25rem 1.5rem;
	}

	@media (max-width: 820px) {
		.nav-status,
		.brand-sub {
			display: none;
		}
	}

	@media (max-width: 640px) {
		.nav-inner {
			padding: 0.45rem 0.75rem;
			gap: 0.45rem;
		}
		.brand-name {
			font-size: 0.98rem;
		}
		.nav-link {
			padding: 0.28rem 0.62rem;
			font-size: 0.76rem;
		}
		.theme-toggle {
			padding: 0.3rem 0.58rem;
			font-size: 0.74rem;
		}
		.main-container {
			padding: 0.7rem 0.75rem 1.2rem;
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
