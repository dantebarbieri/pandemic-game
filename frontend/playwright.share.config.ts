import { defineConfig, devices } from '@playwright/test';
import { DESKTOP, MOBILE } from './e2e/devices';

// Shared replays, from the button to the link opened by someone signed out. It runs a production
// build in front of a real game server whose accounts are made up
// (pandemic-server/examples/share-server.rs). Run it with `pnpm e2e:share`.
const WEB = process.env.SHARE_WEB_PORT ?? '5185';
const API = process.env.SHARE_API_PORT ?? '3185';
const BASE_URL = `http://127.0.0.1:${WEB}/pandemic/`;

export default defineConfig({
	testDir: './e2e',
	testMatch: /share\.spec\.ts/,
	outputDir: './test-results',
	timeout: 60_000,
	expect: { timeout: 15_000 },
	forbidOnly: !!process.env.CI,
	workers: 2,
	reporter: 'list',
	use: { baseURL: BASE_URL, trace: 'retain-on-failure', screenshot: 'only-on-failure', serviceWorkers: 'block' },
	projects: [
		{ name: 'iphone', timeout: 120_000, use: { ...devices['iPhone 13'], viewport: { width: 390, height: 664 } } },
		{ name: 'mobile', use: MOBILE },
		{ name: 'desktop', use: DESKTOP }
	],
	webServer: [
		{
			command: `cargo run -p pandemic-server --example share-server -- ${API}`,
			cwd: '..',
			url: `http://127.0.0.1:${API}/api/health`,
			reuseExistingServer: false,
			timeout: 600_000,
			env: { RUST_LOG: 'warn' }
		},
		{
			command: `pnpm exec vite preview --host 127.0.0.1 --port ${WEB} --strictPort`,
			url: BASE_URL,
			reuseExistingServer: false,
			env: { PANDEMIC_API_URL: `http://127.0.0.1:${API}` }
		}
	]
});
