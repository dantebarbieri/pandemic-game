import { defineConfig } from 'vitest/config';

// Standalone config: the logic under test is plain TypeScript (plus the real
// WASM module under Node), so no SvelteKit plugin is needed.
export default defineConfig({
	test: {
		include: ['src/lib/**/__tests__/**/*.test.ts'],
		environment: 'node'
	}
});
