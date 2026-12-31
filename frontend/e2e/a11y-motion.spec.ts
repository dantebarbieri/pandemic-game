import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { activeAnimations, EVENT_SCENES, openScene, replayScene, setMotion } from './helpers';

/** Short pause so transitions that start when the final state lands can finish. */
const SETTLE_MS = 1200;

type EventScene = (typeof EVENT_SCENES)[number];

/** What each event scene must show once everything has settled, whatever was animated on the way. */
const FINAL_STATE: Record<EventScene, (page: Page) => Promise<void>> = {
	outbreak: async (page) => {
		await expect(page.getByRole('list', { name: /^Outbreak track: 6 of 8/ })).toBeVisible();
	},
	epidemic: async (page) => {
		await expect(page.getByRole('list', { name: /^Infection rate 3, step 4 of 7/ })).toBeVisible();
	},
	cure: async (page) => {
		await expect(page.getByRole('region', { name: 'Game status' }).getByText(/\bCured\b/).first()).toBeVisible();
	},
	eradicated: async (page) => {
		await expect(page.getByRole('region', { name: 'Game status' }).getByText(/Eradicated/).first()).toBeVisible();
	},
	won: async (page) => {
		await expect(page.getByRole('region', { name: 'Game result' }).getByRole('heading', { name: 'Victory' })).toBeVisible();
	},
	'lost-outbreaks': async (page) => {
		await expect(page.getByRole('region', { name: 'Game result' })).toContainText('Eight outbreaks were reached');
	},
	'lost-cubes': async (page) => {
		await expect(page.getByRole('region', { name: 'Game result' })).toContainText('cubes ran out');
	},
	'lost-deck': async (page) => {
		await expect(page.getByRole('region', { name: 'Game result' })).toContainText('player deck ran out');
	}
};

async function expectCalm(page: Page, label: string) {
	await page.waitForTimeout(SETTLE_MS);
	expect(await activeAnimations(page), `animations still running on ${label}`).toEqual([]);
}

test.describe('reduced motion: system preference', () => {
	test.use({ reducedMotion: 'reduce' });

	test('the app follows the system setting', async ({ page }) => {
		await openScene(page, 'board');
		await expect(page.locator('html')).toHaveAttribute('data-motion', 'reduced');
	});

	for (const scene of ['lobby', 'local-setup', 'board', 'hand'] as const) {
		test(`${scene} has nothing animating`, async ({ page }) => {
			await openScene(page, scene);
			await expectCalm(page, scene);
		});
	}

	for (const scene of EVENT_SCENES) {
		test(`${scene} settles without animation and shows its final state`, async ({ page }) => {
			await openScene(page, scene, { autoplay: true });
			await FINAL_STATE[scene](page);
			await expectCalm(page, scene);
			await FINAL_STATE[scene](page);
		});
	}
});

test.describe('motion on', () => {
	// Guards the checks above against passing only because nothing ever animates.
	test('effects do run when motion is allowed, and the final state is the same', async ({ page }) => {
		await openScene(page, 'outbreak', { autoplay: true });
		await setMotion(page, 'full');
		await page.getByRole('button', { name: 'Replay scene' }).click();
		await expect.poll(() => activeAnimations(page).then((list) => list.length), { timeout: 5000 }).toBeGreaterThan(0);
		await FINAL_STATE.outbreak(page);
		await expect(page.getByRole('button', { name: 'Replay scene' })).toBeVisible();
	});
});

test.describe('reduced motion: the Animation control', () => {
	test('the control is labeled and offers "off"', async ({ page }) => {
		await page.goto('./');
		const select = page.getByLabel('Animation');
		await expect(select).toBeVisible();
		await expect(select.locator('option[value="reduced"]')).toHaveText(/off/i);
	});

	test('the choice is remembered across a reload', async ({ page }) => {
		await page.goto('./');
		await setMotion(page, 'reduced');
		await page.reload();
		await expect(page.locator('html')).toHaveAttribute('data-motion', 'reduced');
		await expect(page.getByLabel('Animation')).toHaveValue('reduced');
	});

	for (const scene of EVENT_SCENES) {
		test(`${scene}: replaying with motion off settles without animation`, async ({ page }) => {
			await openScene(page, scene, { autoplay: true });
			await setMotion(page, 'reduced');
			await replayScene(page, scene);
			await FINAL_STATE[scene](page);
			await expectCalm(page, scene);
			await FINAL_STATE[scene](page);
		});
	}

	test('the board and the landing page are calm with motion off', async ({ page }) => {
		await page.goto('./lab?scene=board');
		await setMotion(page, 'reduced');
		await expectCalm(page, 'board');
		await page.goto('./');
		await expectCalm(page, 'landing');
	});
});

test.describe('the other pages respect reduced motion too', () => {
	test.use({ reducedMotion: 'reduce' });

	for (const path of ['./', './rules', './play']) {
		test(`${path} is calm`, async ({ page }) => {
			await page.goto(path);
			await expect(page.locator('html')).toHaveAttribute('data-motion', 'reduced');
			await expectCalm(page, path);
		});
	}
});
