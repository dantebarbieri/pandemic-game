import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

// Builds `replay-check/main.ts` as a Node script (see that file). The components are
// compiled for the server so every replay step can be rendered without a browser.
export default defineConfig({
	plugins: [svelte()],
	build: {
		ssr: 'replay-check/main.ts',
		outDir: 'build-replay-check',
		emptyOutDir: true,
		target: 'node22'
	},
	ssr: { noExternal: true }
});
