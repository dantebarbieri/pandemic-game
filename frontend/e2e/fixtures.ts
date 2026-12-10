import { expect, test as base, type BrowserContext, type Page } from '@playwright/test';

// Dev-server hot-reload noise while source files are being edited: not an app error. The
// assertions on the rendered page still fail if a reload really left the app broken.
const HMR_NOISE = [/^\[vite\]/, /dynamically imported module: .*\.svelte-kit\/generated\/dev\//];
const isHmrRequest = (url: string) => /[?&]t=\d+/.test(url) || url.includes('/.svelte-kit/generated/dev/');

/** Answers `/api/meta` as a game server without shared accounts; the e2e dev server has none. */
export const stubMeta = (target: Page | BrowserContext) =>
	target.route('**/api/meta', (route) =>
		route.fulfill({
			json: { min_players: 2, max_players: 4, difficulties: ['Introductory', 'Standard', 'Heroic'] }
		})
	);

/**
 * Every spec fails on a page error or a `console.error`, so a broken scene or an unexpected
 * network failure cannot pass unnoticed.
 */
export const test = base.extend<{ browserErrors: string[] }>({
	browserErrors: [
		async ({ page }, use) => {
			// No game server runs under the e2e dev server. Every page asks `/api/meta` whether
			// shared accounts are on, so answer as a server without them. Specs that fake a server
			// register their own route, which takes precedence.
			await stubMeta(page);
			const errors: string[] = [];
			page.on('pageerror', (e) => {
				if (!HMR_NOISE.some((re) => re.test(e.message))) errors.push(`pageerror: ${e.message}`);
			});
			page.on('console', (m) => {
				if (m.type() !== 'error') return;
				const text = m.text();
				if (HMR_NOISE.some((re) => re.test(text))) return;
				if (text.startsWith('Failed to load resource') && isHmrRequest(m.location().url)) return;
				errors.push(`console.error: ${text}`);
			});
			await use(errors);
			expect(errors, 'errors reported by the browser').toEqual([]);
		},
		{ auto: true }
	]
});

export { expect };
