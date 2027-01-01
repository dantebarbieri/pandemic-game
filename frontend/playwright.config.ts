import { defineConfig } from '@playwright/test';
import { DESKTOP, MOBILE } from './e2e/devices';

// Specs with their own project or config: captures, the phone-size guards, the PWA flow (which
// needs a production build; see playwright.pwa.config.ts) and shared replays (which need a game
// server; see playwright.share.config.ts).
const SPECIAL = /(capture|mobile|pwa|share)\.spec\.ts/;

const PORT = 5183;
const BASE_URL = `http://127.0.0.1:${PORT}/pandemic/`;

// The suite runs against the Vite dev server, so no build is needed and the WASM bundle is
// whatever is in src/lib/pkg (`pnpm wasm:ensure` builds it when it is missing). To test a
// production build instead, run `pnpm build` and start `vite preview --port 5183 --strictPort`
// yourself: with a server already listening, it is reused as is.
export default defineConfig({
	testDir: './e2e',
	// Vite ignores `test-results/` when watching. Any other folder under the project would make
	// every trace snapshot (an .html file) reload all open pages and starve the tests.
	outputDir: './test-results',
	globalSetup: './e2e/global-setup.ts',
	timeout: 60_000,
	expect: { timeout: 10_000 },
	fullyParallel: true,
	forbidOnly: !!process.env.CI,
	// One retry absorbs a dev-server hot reload that lands mid-test while files are being edited.
	retries: 1,
	workers: process.env.CI ? 2 : 4,
	reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
	use: {
		baseURL: BASE_URL,
		trace: 'retain-on-failure',
		screenshot: 'only-on-failure'
	},
	webServer: {
		command: `node scripts/ensure-wasm.mjs && pnpm exec vite dev --host 127.0.0.1 --port ${PORT} --strictPort --bypass-lock`,
		url: BASE_URL,
		reuseExistingServer: !process.env.CI,
		timeout: 180_000,
		stdout: 'ignore',
		stderr: 'pipe'
	},
	projects: [
		{ name: 'desktop', use: DESKTOP, testIgnore: SPECIAL },
		{ name: 'mobile', use: MOBILE, testIgnore: SPECIAL },
		// Several phone sizes with touch emulation; each describe block sets its own viewport.
		{ name: 'phones', use: MOBILE, testMatch: /mobile\.spec\.ts/ },
		// `pnpm capture`: screenshots and one video per device. It builds its own contexts.
		{ name: 'capture', use: DESKTOP, testMatch: /capture\.spec\.ts/ }
	]
});
