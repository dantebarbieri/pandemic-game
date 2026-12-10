import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

// The dev server proxies `/api` (REST and the room WebSocket) to the Rust
// server so the browser only ever talks to one origin, exactly like nginx does
// in production.
const API_TARGET = process.env.PANDEMIC_API_URL ?? 'http://localhost:8080';

export default defineConfig({
	plugins: [
		// Pure-SPA output: every route is client-rendered and `fallback` is the
		// shell that nginx serves for unknown paths (e.g. /play/ABCD) so the
		// client router can take over.
		sveltekit({
			preprocess: vitePreprocess(),
			adapter: adapter({
				pages: 'build',
				assets: 'build',
				fallback: 'index.html',
				strict: true
			}),
			// Registration is done by src/lib/pwa/update.svelte.ts so it can be skipped in dev
			// and so an update waits for the player's go-ahead.
			serviceWorker: { register: false }
		})
	],
	// The simulator's worker imports the wasm-pack ES module.
	worker: { format: 'es' },
	server: {
		fs: {
			// The wasm-pack output lives in src/lib/pkg; allow the workspace root too.
			allow: ['..']
		},
		proxy: {
			'/api': {
				target: API_TARGET,
				changeOrigin: true,
				ws: true
			}
		}
	},
	preview: {
		proxy: {
			'/api': {
				target: API_TARGET,
				changeOrigin: true,
				ws: true
			}
		}
	}
});
