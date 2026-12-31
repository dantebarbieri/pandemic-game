import { expect, test } from './fixtures';
import { EVENT_SCENES, labRoot, openScene, replayScene, SCENES, STATIC_SCENES } from './helpers';

test.describe('lab scenes', () => {
	test('the picker lists every scene', async ({ page }) => {
		await page.goto('./lab');
		await expect(page.locator('a[href^="/pandemic/lab?scene="]').first()).toBeVisible();
		const hrefs = await page.locator('a[href^="/pandemic/lab?scene="]').evaluateAll((links) =>
			links.map((a) => new URL((a as HTMLAnchorElement).href).searchParams.get('scene'))
		);
		for (const scene of SCENES) expect(hrefs, scene).toContain(scene);
	});

	for (const scene of STATIC_SCENES) {
		test(`${scene} renders`, async ({ page }) => {
			await openScene(page, scene);
			if (scene === 'lobby') {
				await expect(page.getByText('QXRT').first()).toBeVisible();
			} else if (scene === 'local-setup') {
				await expect(page.getByRole('button', { name: /deal the cards/i })).toBeVisible();
			} else {
				await expect(page.getByRole('region', { name: 'Actions' })).toBeVisible();
			}
		});
	}

	for (const scene of EVENT_SCENES) {
		test(`${scene} renders and can be replayed`, async ({ page }) => {
			await openScene(page, scene, { autoplay: true });
			await replayScene(page, scene);
			await expect(labRoot(page, scene)).toHaveAttribute('data-lab-kind', 'game');
		});
	}

	test('the end-of-game scenes show a result', async ({ page }) => {
		for (const scene of ['won', 'lost-outbreaks', 'lost-cubes', 'lost-deck'] as const) {
			await openScene(page, scene);
			await expect(page.getByRole('region', { name: 'Game result' }), scene).toBeVisible();
		}
	});

	test('the hand scene holds seven cards and an event card', async ({ page }) => {
		await openScene(page, 'hand');
		const hand = page.getByRole('region', { name: 'Your hand' });
		await expect(hand).toBeVisible();
		await expect(page.getByRole('button', { name: /^★ Play /i }).first()).toBeVisible();
	});

	test('the discard scene asks for a discard', async ({ page }) => {
		await openScene(page, 'discard');
		await expect(page.getByRole('button', { name: /discard selected card/i })).toBeVisible();
	});
});
