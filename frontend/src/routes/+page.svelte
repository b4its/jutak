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
				<CyberIcon name="terminal" size={16} />
				<span>JUTAK Data Studio</span>
			</div>
			<div class="hub-badges">
				<span class="cyber-badge cyber-badge-csv">CSV</span>
				<span class="cyber-badge cyber-badge-json">JSON</span>
			</div>
		</div>

		<div class="hub-body">
			<p class="prompt-line mono">
				<span class="prompt-host">workspace</span>:<span class="prompt-path">~/media</span>$ ready for csv &amp; json <span class="terminal-cursor" aria-hidden="true"></span>
			</p>

			<h1 class="hub-title display-font">High-Speed CSV &amp; JSON Workspace</h1>
			<p class="hub-desc">
				Open <code>Preprocessing</code> to author, inspect, and stream <strong>.csv</strong> &amp; <strong>.json</strong> datasets directly into organized <code>media/&lt;ip&gt;/sesi1, sesi2/</code> folders with automatic unified merging.
			</p>

			<div class="hub-features">
				<div class="feature-chip chip-csv">
					<CyberIcon name="upload" size={18} />
					<div>
						<div class="feat-title">Batch CSV &amp; JSON Upload</div>
						<div class="feat-sub">Drag &amp; drop files or folders of .csv/.json datasets with live validation and Rust disk streaming.</div>
					</div>
				</div>
				<div class="feature-chip chip-json">
					<CyberIcon name="code" size={18} />
					<div>
						<div class="feat-title">Interactive Studio Editor</div>
						<div class="feat-sub">JSON tree &amp; table explorer, CSV sheet preview, format/minify tools, and instant JSON/CSV conversion.</div>
					</div>
				</div>
				<div class="feature-chip chip-csv">
					<CyberIcon name="layers" size={18} />
					<div>
						<div class="feat-title">Auto-Merge Mixed Datasets</div>
						<div class="feat-sub">Automatically merges all uploaded CSV &amp; JSON files into 1 unified CSV or JSON file under <code>sesiN/merged/</code>.</div>
					</div>
				</div>
				<div class="feature-chip">
					<CyberIcon name="shield" size={18} />
					<div>
						<div class="feat-title">Strict Type Enforcement</div>
						<div class="feat-sub">Validates structure, aligns CSV headers cleanly, and tracks SHA-256 hashes with real-time alerts.</div>
					</div>
				</div>
			</div>

			<div class="hub-actions">
				<a href="/preprocessing?mode=uploader" class="cyber-btn cyber-btn-primary launch-btn">
					<CyberIcon name="upload" size={15} />
					<span>Upload &amp; Merge Files</span>
					<CyberIcon name="chevron-right" size={15} />
				</a>
				<a href="/preprocessing?mode=editor" class="cyber-btn launch-btn">
					<CyberIcon name="code" size={15} />
					<span>Open Studio Editor</span>
				</a>
				<a href="/preprocessing?mode=merge" class="cyber-btn cyber-btn-ghost launch-btn">
					<CyberIcon name="layers" size={15} />
					<span>Merge &amp; Vault</span>
				</a>
				<a href="/attack" class="cyber-btn launch-btn">
					<CyberIcon name="send" size={15} />
					<span>Attack Queue</span>
				</a>
				<a href="/playbook" class="cyber-btn launch-btn">
					<CyberIcon name="shield" size={15} />
					<span>Playbook Hackathon 303</span>
				</a>
			</div>
		</div>
	</div>
</section>

<style>
	.hub-badges {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
	}

	.hub-wrap {
		min-height: calc(100vh - 110px);
		display: flex;
		align-items: center;
		justify-content: center;
		padding: 1.25rem 0;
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
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.75rem;
	}

	.feature-chip {
		display: flex;
		align-items: flex-start;
		gap: 0.65rem;
		padding: 0.95rem;
		border-radius: var(--radius-md);
		border: 1px solid var(--border-dim);
		background: var(--bg-subpanel);
		color: var(--cyber-cyan);
	}

	.feature-chip.chip-csv {
		color: var(--csv-accent);
	}

	.feature-chip.chip-json {
		color: var(--json-accent);
	}

	.feat-title {
		font-size: 0.86rem;
		font-weight: 700;
		color: var(--text-heading);
		margin-bottom: 0.25rem;
	}

	.feat-sub {
		font-size: 0.8rem;
		color: var(--text-secondary);
		line-height: 1.45;
	}

	.feat-sub code {
		font-family: var(--font-mono);
		font-size: 0.74rem;
		color: var(--cyber-sky);
	}

	.hub-actions {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.6rem;
		padding-top: 0.35rem;
	}

	.launch-btn {
		padding: 0.72rem 1.3rem;
		font-size: 0.84rem;
	}

	@media (max-width: 640px) {
		.hub-features {
			grid-template-columns: 1fr;
		}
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
