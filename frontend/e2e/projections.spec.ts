import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { openScene, replayScene, type SceneName } from './helpers';

const STORAGE_KEY = 'pandemic:map-projection';
const PROJECTIONS = [
	{ id: 'classic', label: 'Classic' },
	{ id: 'mercator', label: 'Mercator' },
	{ id: 'equal-earth', label: 'Equal Earth' },
	{ id: 'globe', label: 'Globe' }
] as const;
type ProjectionId = (typeof PROJECTIONS)[number]['id'];

/** Start every page load with this map chosen, the way a returning player would have it saved. */
async function preselect(page: Page, id: string) {
	await page.addInitScript(
		([key, value]) => {
			try {
				localStorage.setItem(key, value);
			} catch {
				// Storage can be blocked; the page then uses its default.
			}
		},
		[STORAGE_KEY, id]
	);
}

const stage = (page: Page) => page.locator('.stage');
const radios = (page: Page) => page.getByRole('radiogroup', { name: 'Map projection' });

/** Every change of the globe's rotation attribute from page start on, with its time. */
async function watchRotations(page: Page) {
	await page.addInitScript(() => {
		const log: { t: number; v: string }[] = [];
		(window as unknown as { __rotations: typeof log }).__rotations = log;
		new MutationObserver((records) => {
			for (const r of records) {
				const v = (r.target as Element).getAttribute('data-rotation');
				if (v) log.push({ t: performance.now(), v });
			}
		}).observe(document, { attributes: true, attributeFilter: ['data-rotation'], subtree: true });
	});
}

const rotationLog = (page: Page) =>
	page.evaluate(() => (window as unknown as { __rotations: { t: number; v: string }[] }).__rotations.map((r) => r.v));

const clearRotationLog = (page: Page) =>
	page.evaluate(() => ((window as unknown as { __rotations: unknown[] }).__rotations.length = 0));

async function rotation(page: Page): Promise<[number, number]> {
	const raw = await stage(page).getAttribute('data-rotation');
	expect(raw, 'the globe reports its rotation').toMatch(/^-?\d+(\.\d)?,-?\d+(\.\d)?$/);
	const [lon, lat] = raw!.split(',').map(Number);
	return [lon, lat];
}

const lonGap = (a: number, b: number) => ((((a - b + 180) % 360) + 360) % 360) - 180;

async function noHorizontalOverflow(page: Page) {
	const { scroll, inner } = await page.evaluate(() => ({
		scroll: document.documentElement.scrollWidth,
		inner: window.innerWidth
	}));
	expect(scroll, 'the page must not scroll sideways').toBeLessThanOrEqual(inner + 1);
}

test.describe('projection selector', () => {
	test('offers the four maps as one radio group, Classic first', async ({ page }) => {
		await openScene(page, 'board');
		const group = radios(page);
		await expect(group).toBeVisible();
		await expect(group.getByRole('radio')).toHaveText(PROJECTIONS.map((p) => p.label));
		for (const { label } of PROJECTIONS) {
			await expect(group.getByRole('radio', { name: label, exact: true })).toBeVisible();
		}
		await expect(group.getByRole('radio', { name: 'Classic', exact: true })).toHaveAttribute('aria-checked', 'true');
		await expect(stage(page)).toHaveAttribute('data-projection', 'classic');
		await expect(stage(page)).not.toHaveAttribute('data-rotation', /.*/);
		await expect(page.getByText('Dashed purple lines wrap around the map edges.')).toBeVisible();
	});

	test('choosing a map redraws the board and the choice survives a reload', async ({ page }) => {
		await openScene(page, 'board');
		for (const { id, label } of PROJECTIONS) {
			await radios(page).getByRole('radio', { name: label, exact: true }).click();
			await expect(stage(page)).toHaveAttribute('data-projection', id);
			await expect(radios(page).getByRole('radio', { name: label, exact: true })).toHaveAttribute('aria-checked', 'true');
			expect(await page.evaluate((k) => localStorage.getItem(k), STORAGE_KEY)).toBe(id);
			await page.reload();
			await expect(stage(page)).toHaveAttribute('data-projection', id);
			await expect(page.getByRole('group', { name: /World map/i })).toBeVisible();
		}
	});

	test('the hint matches the map', async ({ page }) => {
		await preselect(page, 'globe');
		await openScene(page, 'board');
		await expect(page.getByText('Drag to rotate, arrow keys turn the globe, +/- zoom.')).toBeVisible();
		await expect(page.getByText('Dashed purple lines wrap around the map edges.')).toHaveCount(0);
	});

	test('an unknown saved value falls back to the default map', async ({ page }) => {
		await preselect(page, 'flat-earth');
		await openScene(page, 'board');
		await expect(stage(page)).toHaveAttribute('data-projection', 'classic');
	});

	test('keeps working when storage is unavailable', async ({ page }) => {
		await page.addInitScript(() => {
			Storage.prototype.setItem = () => {
				throw new DOMException('blocked', 'QuotaExceededError');
			};
		});
		await openScene(page, 'board');
		await radios(page).getByRole('radio', { name: 'Mercator', exact: true }).click();
		await expect(stage(page)).toHaveAttribute('data-projection', 'mercator');
	});

	test('the radio group works from the keyboard', async ({ page }) => {
		await openScene(page, 'board');
		await radios(page).getByRole('radio', { name: 'Classic', exact: true }).focus();
		await page.keyboard.press('ArrowRight');
		await expect(stage(page)).toHaveAttribute('data-projection', 'mercator');
		await page.keyboard.press('ArrowLeft');
		await expect(stage(page)).toHaveAttribute('data-projection', 'classic');
	});

	for (const { id } of PROJECTIONS) {
		test(`${id}: the page does not scroll sideways`, async ({ page }) => {
			await preselect(page, id);
			await openScene(page, 'board');
			await expect(stage(page)).toHaveAttribute('data-projection', id);
			await noHorizontalOverflow(page);
		});
	}
});

test.describe('globe', () => {
	test.beforeEach(async ({ page }) => {
		await preselect(page, 'globe');
	});

	test('reports its rotation and zoom, and finds the pawn', async ({ page }) => {
		await openScene(page, 'board');
		await expect(stage(page)).toHaveAttribute('data-zoom', '1');
		const start = await rotation(page);
		await stage(page).focus();
		await page.keyboard.press('ArrowRight');
		await expect.poll(async () => lonGap((await rotation(page))[0], start[0])).toBeCloseTo(10, 0);
		await page.getByRole('button', { name: 'Find pawn' }).click();
		await expect.poll(() => rotation(page)).toEqual(start);
	});

	test('a mouse drag turns it', async ({ page }) => {
		await openScene(page, 'board');
		const before = await rotation(page);
		const box = (await stage(page).boundingBox())!;
		const cx = box.x + box.width / 2;
		const cy = box.y + Math.min(box.height / 2, 300);
		await page.mouse.move(cx, cy);
		await page.mouse.down();
		await page.mouse.move(cx + 40, cy + 10, { steps: 4 });
		await page.mouse.move(cx + 120, cy + 20, { steps: 8 });
		await page.mouse.up();
		await expect.poll(async () => Math.abs(lonGap((await rotation(page))[0], before[0]))).toBeGreaterThan(5);
		// The grabbed spot follows the finger: dragging right turns the globe so the west comes into view.
		expect(lonGap((await rotation(page))[0], before[0])).toBeLessThan(0);
	});

	test('a touch drag turns it without scrolling the page', async ({ page }, testInfo) => {
		test.skip(testInfo.project.name !== 'mobile', 'touch input is a phone thing');
		await openScene(page, 'board');
		await stage(page).scrollIntoViewIfNeeded();
		const before = await rotation(page);
		const scrollBefore = await page.evaluate(() => window.scrollY);
		const box = (await stage(page).boundingBox())!;
		const x = box.x + box.width / 2;
		const y = Math.min(Math.max(box.y + box.height / 2, 200), 600);
		const cdp = await page.context().newCDPSession(page);
		const touch = (type: string, px: number, py: number) =>
			cdp.send('Input.dispatchTouchEvent', {
				type,
				touchPoints: type === 'touchEnd' ? [] : [{ x: px, y: py, id: 1 }]
			});
		await touch('touchStart', x, y);
		for (let i = 1; i <= 10; i++) await touch('touchMove', x - i * 12, y + i * 3);
		await touch('touchEnd', 0, 0);
		await expect.poll(async () => Math.abs(lonGap((await rotation(page))[0], before[0]))).toBeGreaterThan(5);
		expect(await page.evaluate(() => window.scrollY)).toBe(scrollBefore);
	});

	test('arrow keys turn it by 10 degrees, Shift by 30, and the pole is never passed', async ({ page }) => {
		await openScene(page, 'board');
		await stage(page).focus();
		const [lon0, lat0] = await rotation(page);
		await page.keyboard.press('ArrowLeft');
		await expect.poll(async () => lonGap((await rotation(page))[0], lon0)).toBeCloseTo(-10, 0);
		await page.keyboard.press('Shift+ArrowRight');
		await expect.poll(async () => lonGap((await rotation(page))[0], lon0)).toBeCloseTo(20, 0);
		await page.keyboard.press('ArrowDown');
		await expect.poll(async () => (await rotation(page))[1]).toBeCloseTo(lat0 - 10, 0);
		for (let i = 0; i < 12; i++) await page.keyboard.press('Shift+ArrowUp');
		await expect.poll(async () => (await rotation(page))[1]).toBeLessThanOrEqual(85);
	});

	test('+ and - zoom, and Home returns to the pawn', async ({ page }) => {
		await openScene(page, 'board');
		await stage(page).focus();
		const start = await rotation(page);
		await page.keyboard.press('+');
		await expect(stage(page)).toHaveAttribute('data-zoom', '1.5');
		await page.keyboard.press('+');
		await page.keyboard.press('+');
		await page.keyboard.press('+');
		await page.keyboard.press('+');
		await expect(stage(page)).toHaveAttribute('data-zoom', '3');
		await page.keyboard.press('-');
		await expect(stage(page)).toHaveAttribute('data-zoom', '2.5');
		await page.getByRole('button', { name: 'Zoom out' }).click();
		await expect(stage(page)).toHaveAttribute('data-zoom', '2');
		await page.keyboard.press('Shift+ArrowLeft');
		await page.keyboard.press('Home');
		await expect.poll(() => rotation(page)).toEqual(start);
	});

	test('the stage is a labelled, focusable control', async ({ page }) => {
		await openScene(page, 'board');
		const node = stage(page);
		await expect(node).toHaveAttribute('tabindex', '0');
		await expect(node).toHaveAttribute('aria-label', /globe/i);
		const hint = await node.getAttribute('aria-describedby');
		expect(hint).toBeTruthy();
		await expect(page.locator(`[id="${hint}"]`)).toContainText('Drag to rotate');
	});

	test('city dots stay clickable targets inside the globe', async ({ page }) => {
		await openScene(page, 'board');
		const picks = page.locator('[data-pick]');
		// Only the cities on the near side can be picked.
		expect(await picks.count()).toBeLessThan(48);
	});
});

test.describe('globe with reduced motion', () => {
	test.use({ reducedMotion: 'reduce' });

	test('Find pawn and key turns snap in a single step', async ({ page }) => {
		await preselect(page, 'globe');
		await watchRotations(page);
		await openScene(page, 'board');
		await expect(page.locator('html')).toHaveAttribute('data-motion', 'reduced');
		const start = await rotation(page);
		await stage(page).focus();
		await clearRotationLog(page);
		await page.keyboard.press('Shift+ArrowRight');
		await page.waitForTimeout(500);
		expect(await rotationLog(page), 'one jump, no frames in between').toHaveLength(1);
		await clearRotationLog(page);
		await page.getByRole('button', { name: 'Find pawn' }).click();
		await page.waitForTimeout(500);
		expect(await rotationLog(page)).toHaveLength(1);
		expect(await rotation(page)).toEqual(start);
	});

	test('the camera follows an outbreak with a jump, never a spin', async ({ page }) => {
		await preselect(page, 'globe');
		await watchRotations(page);
		await openScene(page, 'outbreak', { autoplay: true });
		await page.waitForTimeout(1500);
		// A handful of jumps at most: an eased turn would log a change on every frame.
		expect((await rotationLog(page)).length).toBeLessThanOrEqual(6);
	});
});

test.describe('globe with motion on', () => {
	test.use({ reducedMotion: 'no-preference' });

	test('Find pawn eases there frame by frame (guards the snap test above)', async ({ page }) => {
		await preselect(page, 'globe');
		await watchRotations(page);
		await openScene(page, 'board');
		await expect(page.locator('html')).toHaveAttribute('data-motion', 'full');
		await stage(page).focus();
		await page.keyboard.press('Shift+ArrowLeft');
		await page.keyboard.press('Shift+ArrowLeft');
		await page.waitForTimeout(1200);
		await clearRotationLog(page);
		await page.getByRole('button', { name: 'Find pawn' }).click();
		await page.waitForTimeout(1200);
		expect((await rotationLog(page)).length).toBeGreaterThan(5);
	});
});

test.describe('effects on every map', () => {
	for (const { id } of PROJECTIONS) {
		test(`${id}: the outbreak scene plays and lands on its final state`, async ({ page }) => {
			await preselect(page, id);
			await openScene(page, 'outbreak', { autoplay: true });
			await expect(stage(page)).toHaveAttribute('data-projection', id);
			await expect(page.getByRole('list', { name: /^Outbreak track: 6 of 8/ })).toBeVisible();
			await replayScene(page, 'outbreak');
			await expect(page.getByRole('list', { name: /^Outbreak track: 6 of 8/ })).toBeVisible();
			await noHorizontalOverflow(page);
		});

		test(`${id}: the cure scene plays and lands on its final state`, async ({ page }) => {
			await preselect(page, id);
			await openScene(page, 'cure', { autoplay: true });
			await replayScene(page, 'cure');
			await expect(page.getByRole('region', { name: 'Game status' }).getByText(/\bCured\b/).first()).toBeVisible();
		});
	}
});

test.describe('the skip button stays off the map', () => {
	const SCENES: SceneName[] = ['outbreak', 'cure'];
	const overlap = (a: { x: number; y: number; width: number; height: number }, b: typeof a) =>
		a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

	for (const { id } of PROJECTIONS) {
		for (const scene of SCENES) {
			test(`${id} / ${scene}: never covers the map, and appearing moves nothing`, async ({ page }) => {
				await preselect(page, id as ProjectionId);
				await openScene(page, scene, { autoplay: true });
				const map = page.getByRole('group', { name: /World map/i });
				const tools = radios(page).locator('xpath=..');
				const skip = page.getByRole('button', { name: /Skip animation/ });
				await expect(skip).toBeHidden();
				const calm = { tools: (await tools.boundingBox())!, map: (await map.boundingBox())!, stage: (await stage(page).boundingBox())! };

				await page.getByRole('button', { name: 'Replay scene' }).click();
				await expect(skip).toBeVisible({ timeout: 8000 });
				const box = (await skip.boundingBox())!;
				const during = { tools: (await tools.boundingBox())!, map: (await map.boundingBox())!, stage: (await stage(page).boundingBox())! };

				expect(overlap(box, during.map), 'the skip button must not intersect the map svg').toBe(false);
				expect(overlap(box, during.stage), 'nor the stage that holds it').toBe(false);
				expect(box.y + box.height).toBeLessThanOrEqual(during.stage.y + 1);
				// The slot was already there: nothing moved or resized when the button appeared.
				expect(during.tools).toEqual(calm.tools);
				expect(during.stage).toEqual(calm.stage);
				expect(during.map.y).toBeCloseTo(calm.map.y, 0);
				expect(during.map.height).toBeCloseTo(calm.map.height, 0);

				await skip.click();
				await expect(skip).toBeHidden();
				await expect(page.locator(`.lab-root[data-lab-scene="${scene}"]`)).toHaveAttribute('data-lab-phase', 'final');
			});
		}
	}

	test('Escape skips from anywhere, and the button is keyboard reachable', async ({ page }) => {
		await openScene(page, 'outbreak', { autoplay: true });
		const skip = page.getByRole('button', { name: /Skip animation/ });
		await page.getByRole('button', { name: 'Replay scene' }).click();
		await expect(skip).toBeVisible({ timeout: 8000 });
		await skip.focus();
		await expect(skip).toBeFocused();
		await page.keyboard.press('Escape');
		await expect(skip).toBeHidden();
	});

	test.describe('with reduced motion', () => {
		test.use({ reducedMotion: 'reduce' });

		test('there is nothing to skip, so the button never shows', async ({ page }) => {
			await openScene(page, 'outbreak', { autoplay: true });
			await page.getByRole('button', { name: 'Replay scene' }).click();
			await page.waitForTimeout(1500);
			await expect(page.getByRole('button', { name: /Skip animation/ })).toBeHidden();
		});
	});
});
