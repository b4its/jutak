<script lang="ts">
	import CyberIcon from '#lib/components/CyberIcon.svelte';
</script>

<svelte:head>
	<title>JUTAK // Cyber Terminal Hub</title>
</svelte:head>

<section class="hub-wrap">
	<div class="cyber-panel hub-card">
		<div class="cyber-panel-header">
			<div class="terminal-label">
				<CyberIcon name="terminal" size={15} />
				<span>JUTAK // COMMAND_GATEWAY</span>
			</div>
			<span class="cyber-badge cyber-badge-cyan">ROUTE READY</span>
		</div>

		<div class="hub-body">
			<p class="prompt-line mono">
				<span class="prompt-host">root@jutak</span>:<span class="prompt-path">~</span>$ ./init --target /attack <span class="terminal-cursor" aria-hidden="true"></span>
			</p>

			<h1 class="hub-title">Cyberpunk Terminal Workspace</h1>
			<p class="hub-desc">
				Access the <code>/attack</code> route for high-throughput CSV &amp; JSON dataset editing, inspection, and upload into <code>media/csv</code> and <code>media/json</code>.
			</p>

			<div class="hub-features">
				<div class="feature-chip">
					<CyberIcon name="upload" size={16} />
					<div>
						<div class="feat-title mono">CSV &amp; JSON INGESTION</div>
						<div class="feat-sub">Drag &amp; drop strictly .csv and .json files, inspect SHA-256, and stream to Rust.</div>
					</div>
				</div>
				<div class="feature-chip">
					<CyberIcon name="code" size={16} />
					<div>
						<div class="feat-title mono">CSV &amp; JSON DATA EDITOR</div>
						<div class="feat-sub">Edit structured JSON objects/arrays and CSV tables with syntax checks and presets.</div>
					</div>
				</div>
				<div class="feature-chip">
					<CyberIcon name="shield" size={16} />
					<div>
						<div class="feat-title mono">LIVE TABLE &amp; JSON PREVIEW</div>
						<div class="feat-sub">Real-time split render with light/dark canvas toggle and instant format validation.</div>
					</div>
				</div>
			</div>

			<div class="hub-actions">
				<a href="/attack" class="cyber-btn cyber-btn-primary launch-btn">
					<CyberIcon name="play" size={15} />
					<span>OPEN /ATTACK CONSOLE</span>
					<CyberIcon name="chevron-right" size={15} />
				</a>
			</div>
		</div>
	</div>
</section>

<style>
	.hub-wrap {
		min-height: calc(100vh - 110px);
		display: flex;
		align-items: center;
		justify-content: center;
		padding: 1rem 0;
	}

	.hub-card {
		width: 100%;
		max-width: 780px;
	}

	.hub-body {
		padding: 2rem 1.75rem;
		display: flex;
		flex-direction: column;
		gap: 1.25rem;
	}

	.prompt-line {
		margin: 0;
		font-size: 0.85rem;
		color: var(--text-secondary);
	}

	.prompt-host {
		color: var(--cyber-cyan);
		font-weight: 700;
	}

	.prompt-path {
		color: var(--cyber-sky);
	}

	.hub-title {
		margin: 0;
		font-size: clamp(1.65rem, 3.2vw, 2.4rem);
		font-weight: 700;
		letter-spacing: 0.025em;
		text-transform: uppercase;
		color: var(--text-heading);
	}

	.hub-desc {
		margin: 0;
		font-size: 0.98rem;
		color: var(--text-secondary);
		max-width: 62ch;
	}

	.hub-desc code {
		font-family: var(--font-mono);
		color: var(--badge-cyan-text);
		background: var(--badge-cyan-bg);
		padding: 0.1rem 0.42rem;
		border-radius: 4px;
		border: 1px solid var(--badge-cyan-border);
	}

	.hub-features {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(210px, 100%), 1fr));
		gap: 0.75rem;
	}

	.feature-chip {
		display: flex;
		align-items: flex-start;
		gap: 0.65rem;
		padding: 0.85rem;
		border-radius: var(--radius-md);
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
		color: var(--cyber-cyan);
	}

	.feat-title {
		font-size: 0.75rem;
		font-weight: 700;
		color: var(--text-primary);
		margin-bottom: 0.2rem;
	}

	.feat-sub {
		font-size: 0.78rem;
		color: var(--text-muted);
		line-height: 1.4;
	}

	.hub-actions {
		padding-top: 0.35rem;
	}

	.launch-btn {
		padding: 0.72rem 1.3rem;
		font-size: 0.84rem;
	}

	@media (max-width: 640px) {
		.hub-wrap {
			min-height: auto;
			padding: 0.5rem 0;
		}
		.hub-body {
			padding: 1.25rem 1rem;
			gap: 1rem;
		}
		.launch-btn {
			width: 100%;
		}
	}
</style>
