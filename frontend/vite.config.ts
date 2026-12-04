import adapter from '@sveltejs/adapter-auto';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

const backendTarget =
	(globalThis as { process?: { env?: Record<string, string | undefined> } }).process?.env
		?.JUTAK_BACKEND_URL || 'http://127.0.0.1:8080';

export default defineConfig({
	server: {
		proxy: {
			'/api': {
				target: backendTarget,
				changeOrigin: true
			}
		}
	},
	preview: {
		proxy: {
			'/api': {
				target: backendTarget,
				changeOrigin: true
			}
		}
	},
	plugins: [
		sveltekit({
			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},

			// adapter-auto only supports some environments, see https://svelte.dev/docs/kit/adapter-auto for a list.
			// If your environment is not supported, or you settled on a specific environment, switch out the adapter.
			// See https://svelte.dev/docs/kit/adapters for more information about adapters.
			adapter: adapter()
		})
	]
});
