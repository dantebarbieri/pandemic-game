import { expect, test, type Page } from '@playwright/test';

// A won Standard game (seed 1), re-simulated in the browser.
const WATCH = './replay?seed=1&difficulty=Standard&lineup=rollout,heuristic';

async function openFinalStep(page: Page) {
	await page.goto(WATCH);
	await expect(page.getByTestId('replay-step')).toBeVisible({ timeout: 120_000 });
	await page.getByRole('button', { name: 'Last step' }).click();
	const skip = page.getByRole('button', { name: /Skip animation/ });
	if (await skip.isVisible()) await skip.click();
	await expect(page.locator('section[aria-label="Game result"] .card')).toBeVisible({ timeout: 20_000 });
}

/** Elements in the result banner whose content is wider than their box. */
function bannerOverflow(page: Page) {
	return page.evaluate(() => {
		const banner = document.querySelector('section[aria-label="Game result"]');
		if (!banner) return ['no banner'];
		const bad: string[] = [];
		for (const el of banner.querySelectorAll<HTMLElement>('.cure, .stat, .cure-text strong, .cure-text small, dt, dd')) {
			if (el.scrollWidth > el.clientWidth + 1) bad.push(`${el.className}: ${el.textContent?.trim()}`);
		}
		return bad;
	});
}

for (const [width, height] of [
	[1280, 800],
	[1920, 1080],
	[2560, 1440]
]) {
	test(`a watched replay uses the full width at ${width}px without overflow`, async ({ page }) => {
		test.setTimeout(180_000);
		await page.setViewportSize({ width, height });
		await openFinalStep(page);

		const layout = await page.evaluate(() => {
			const map = document.querySelector<HTMLElement>('.board')?.getBoundingClientRect();
			return {
				scrollWidth: document.documentElement.scrollWidth,
				mapWidth: map?.width ?? 0
			};
		});
		expect(layout.scrollWidth).toBeLessThanOrEqual(width);
		// Same layout as a live game: the board column fills the width beside the 22rem side panel.
		expect(layout.mapWidth).toBeGreaterThan(width - 30 * 16);
		expect(await bannerOverflow(page)).toEqual([]);
	});
}

test('the result banner never overflows as the board column narrows', async ({ page }) => {
	test.setTimeout(180_000);
	await page.setViewportSize({ width: 1280, height: 800 });
	await openFinalStep(page);
	for (const width of [1020, 900, 760, 600, 420, 375, 320]) {
		await page.setViewportSize({ width, height: 800 });
		await page.waitForTimeout(150);
		expect(await bannerOverflow(page), `at ${width}px`).toEqual([]);
		const scrollWidth = await page.evaluate(() => document.documentElement.scrollWidth);
		expect(scrollWidth, `at ${width}px`).toBeLessThanOrEqual(width);
	}
});
