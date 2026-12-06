import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig, type Plugin, type ProxyOptions } from 'vite';

interface NodeChildProcessLike {
	killed?: boolean;
	exitCode?: number | null;
	kill: (signal?: string) => boolean;
	stderr?: { on: (event: string, listener: (chunk: { toString: () => string }) => void) => void };
	once: {
		(event: 'error', listener: (err: Error) => void): void;
		(event: 'exit', listener: () => void): void;
	};
}

interface NodeProcessLike {
	pid?: number;
	env?: Record<string, string | undefined>;
	getBuiltinModule?: <T = unknown>(id: string) => T | undefined;
	once?: (event: string, listener: () => void) => void;
	kill?: (pid: number, signal?: string) => void;
}

const RUST_STATE_SYM = Symbol.for('jutak.rust.autostart.state');

interface RustAutostartState {
	activeToken: number;
	child: NodeChildProcessLike | null;
	exitHookAttached: boolean;
}

interface ProxyErrorEventTarget {
	on?: (
		event: string,
		listener: (
			err: { code?: string; message?: string },
			req: unknown,
			res: {
				headersSent?: boolean;
				writableEnded?: boolean;
				writeHead?: (status: number, headers: Record<string, string>) => void;
				end?: (body: string) => void;
			}
		) => void
	) => void;
}

const nodeProcess = (globalThis as { process?: NodeProcessLike }).process;
const backendUrl = new URL('../backend/', import.meta.url);
const backendDirPath = decodeURIComponent(backendUrl.pathname);
const defaultMediaDirPath = decodeURIComponent(new URL('../media', import.meta.url).pathname);
const backendReleasePath = decodeURIComponent(
	new URL('./target/release/backend', backendUrl).pathname
);
const backendTarget = nodeProcess?.env?.JUTAK_BACKEND_URL || 'http://127.0.0.1:8080';

async function isBackendHealthy(url: string): Promise<boolean> {
	try {
		const res = await fetch(`${url.replace(/\/$/, '')}/api/health`, {
			signal: AbortSignal.timeout(500)
		});
		return res.ok;
	} catch {
		return false;
	}
}

function createApiProxy(): Record<string, string | ProxyOptions> {
	return {
		'/api': {
			target: backendTarget,
			changeOrigin: true,
			xfwd: true,
			timeout: 600_000,
			proxyTimeout: 600_000,
			configure: (proxy) => {
				const emitter = proxy as unknown as ProxyErrorEventTarget;
				emitter.on?.('error', (err, _req, res) => {
					if (!res || typeof res.writeHead !== 'function' || typeof res.end !== 'function') return;
					if (res.headersSent || res.writableEnded) return;
					const code = err?.code || err?.message || 'ECONNREFUSED';
					res.writeHead(502, { 'Content-Type': 'application/json; charset=utf-8' });
					res.end(
						JSON.stringify({
							ok: false,
							error: `Rust backend server unreachable at ${backendTarget} (${code}).`
						})
					);
				});
			}
		}
	};
}

async function ensureLocalRustBackend(
	logger: { warn: (msg: string) => void; info?: (msg: string) => void },
	httpServer: { once: (event: string, listener: () => void) => unknown } | null | undefined
): Promise<void> {
	if (nodeProcess?.env?.JUTAK_AUTO_BACKEND === '0') return;

	let parsed: URL;
	try {
		parsed = new URL(backendTarget);
	} catch {
		return;
	}
	const isLocal = parsed.hostname === '127.0.0.1' || parsed.hostname === 'localhost';
	if (!isLocal) return;

	const port = Number(parsed.port || 8080);
	if (!Number.isFinite(port) || port <= 0) return;

	const globalStore = globalThis as Record<symbol, RustAutostartState | undefined>;
	const state: RustAutostartState =
		globalStore[RUST_STATE_SYM] ??
		(globalStore[RUST_STATE_SYM] = {
			activeToken: 0,
			child: null,
			exitHookAttached: false
		});

	const myToken = ++state.activeToken;

	const stopTrackedChild = () => {
		if (state.child && !state.child.killed && state.child.exitCode === null) {
			state.child.kill('SIGTERM');
		}
		state.child = null;
	};

	if (!state.exitHookAttached) {
		state.exitHookAttached = true;
		nodeProcess?.once?.('exit', stopTrackedChild);
		for (const sig of ['SIGINT', 'SIGTERM', 'SIGHUP'] as const) {
			nodeProcess?.once?.(sig, () => {
				stopTrackedChild();
				if (nodeProcess?.pid) {
					nodeProcess.kill?.(nodeProcess.pid, sig);
				}
			});
		}
	}

	httpServer?.once('close', () => {
		// Only terminate the managed Rust backend on actual server shutdown,
		// not during a Vite config hot-reload when a newer server token took over.
		if (state.activeToken === myToken) {
			stopTrackedChild();
		}
	});

	if (await isBackendHealthy(backendTarget)) return;

	const fsMod = nodeProcess?.getBuiltinModule?.<{ existsSync: (p: string) => boolean }>('node:fs');
	const cpMod = nodeProcess?.getBuiltinModule?.<{
		spawn: (
			cmd: string,
			args: string[],
			opts: {
				cwd: string;
				env: Record<string, string | undefined>;
				stdio: [string, string, string];
			}
		) => NodeChildProcessLike;
	}>('node:child_process');

	if (!fsMod || !cpMod) return;

	const useBinary = fsMod.existsSync(backendReleasePath);
	const cmd = useBinary ? backendReleasePath : 'cargo';
	const args = useBinary ? [] : ['run', '--release'];

	let child: NodeChildProcessLike | null = null;
	try {
		child = cpMod.spawn(cmd, args, {
			cwd: backendDirPath,
			env: {
				JUTAK_MEDIA_DIR: defaultMediaDirPath,
				...(nodeProcess?.env ?? {}),
				JUTAK_PORT: String(port)
			},
			stdio: ['ignore', 'pipe', 'pipe']
		});
		state.child = child;
	} catch (err) {
		logger.warn(`[jutak-rust] failed to start Rust backend automatically: ${String(err)}`);
		return;
	}

	child.stderr?.on('data', (chunk) => {
		const line = chunk.toString().trim();
		if (line) logger.warn(`[jutak-rust] ${line}`);
	});
	child.once('error', (err) => {
		logger.warn(`[jutak-rust] backend process error: ${err.message}`);
	});

	// Wait briefly so initial /api/health checks right after server boot see ONLINE
	for (let i = 0; i < 20; i++) {
		if (await isBackendHealthy(backendTarget)) break;
		await new Promise((r) => setTimeout(r, 100));
	}
}

function jutakRustBackendPlugin(): Plugin {
	return {
		name: 'jutak-rust-backend-autostart',
		enforce: 'post',
		async configureServer(server) {
			await ensureLocalRustBackend(server.config.logger, server.httpServer);
		},
		async configurePreviewServer(server) {
			await ensureLocalRustBackend(server.config.logger, server.httpServer);
		}
	};
}

export default defineConfig({
	server: {
		host: '0.0.0.0',
		port: 5173,
		proxy: createApiProxy()
	},
	preview: {
		host: '0.0.0.0',
		port: 4173,
		proxy: createApiProxy()
	},
	plugins: [
		jutakRustBackendPlugin(),
		sveltekit({
			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},

			adapter: adapter({
				pages: 'build',
				assets: 'build',
				fallback: '200.html',
				precompress: false,
				strict: true
			})
		})
	]
});
