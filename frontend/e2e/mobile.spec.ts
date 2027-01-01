import { type Locator, type Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { enterFakeRoom, installFakeRoom } from './fake-room';
import { activeAnimations, setMotion, startLocalGame, useFixedSeed } from './helpers';

// Phone-sized guards: no sideways scrolling, finger-sized targets, nothing covering the main
// actions. Runs in the `phones` project with touch emulation at several real phone sizes.

const SIZES = [
	{ name: '320x568', width: 320, height: 568 },
	{ name: '375x667', width: 375, height: 667 },
	{ name: '360x740', width: 360, height: 740 },
	{ name: '390x844', width: 390, height: 844 },
	{ name: '412x915', width: 412, height: 915 },
	{ name: '844x390 landscape', width: 844, height: 390 }
] as const;

/** Smallest side of a touch target. Map-adjacent controls are dense, so 40 is the floor. */
const MIN_TARGET = 40;

async function noSidewaysScroll(page: Page) {
	// Compare with the configured width: with touch emulation the layout viewport (and so
	// innerWidth) grows to fit content that is too wide, which would hide the overflow.
	const width = page.viewportSize()!.width;
	const scrollWidth = await page.evaluate(() => document.documentElement.scrollWidth);
	expect(scrollWidth, 'document is wider than the viewport').toBeLessThanOrEqual(width);
}

/** Interactive controls that are on screen and too small to hit with a finger. */
async function smallTargets(page: Page): Promise<string[]> {
	return page.evaluate((min) => {
		const sel = 'button, a[href], select, summary, [role="radio"], input:not([type="hidden"])';
		const out: string[] = [];
		for (const el of document.querySelectorAll<HTMLElement>(sel)) {
			// A visually hidden radio is operated through its label.
			const box = el.matches('input[type="radio"], input[type="checkbox"]')
				? (el.closest('label') ?? el).getBoundingClientRect()
				: el.getBoundingClientRect();
			const cs = getComputedStyle(el);
			if (box.width === 0 || box.height === 0 || cs.visibility === 'hidden' || cs.display === 'none') continue;
			if (box.bottom < 0 || box.top > document.documentElement.scrollHeight) continue;
			if (el.closest('.skip')) continue; // off-screen until focused
			if (el.closest('p, li') && el.tagName === 'A') continue; // links inside running text
			if (Math.round(box.width) < min || Math.round(box.height) < min) {
				const label = (el.getAttribute('aria-label') ?? el.textContent ?? '').trim().slice(0, 24);
				out.push(`${el.tagName.toLowerCase()}[${label}] ${Math.round(box.width)}x${Math.round(box.height)}`);
			}
		}
		return [...new Set(out)];
	}, MIN_TARGET);
}

/** The element is what a finger would hit at its center, so nothing is stacked on top of it. */
async function isTappable(locator: Locator): Promise<boolean> {
	await locator.evaluate((el) => el.scrollIntoView({ block: 'center' }));
	return locator.evaluate((el) => {
		const r = el.getBoundingClientRect();
		const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
		return !!hit && (el === hit || el.contains(hit));
	});
}

/** Every badge is a full touch target, and a tap opens its bubble inside the screen. */
async function badgesWork(page: Page, count: number, scope: Page | Locator = page) {
	const badges = scope.getByTestId('bot-badge');
	const bubble = page.getByTestId('bot-bubble');
	await expect(badges).toHaveCount(count);
	const layout = () => page.evaluate(() => [document.documentElement.scrollWidth, document.documentElement.scrollHeight]);
	// A new board is still settling; a tap needs the badge to stay put.
	let last = '';
	await expect
		.poll(async () => last === (last = String(await layout())), { intervals: [400] })
		.toBe(true);
	const { width, height } = page.viewportSize()!;
	for (const badge of await badges.all()) {
		await badge.evaluate((el) => el.scrollIntoView({ block: 'center' }));
		// 44 px each way, not covered or clipped at the corners, and not on top of another control.
		const missed = await badge.evaluate((el) => {
			const r = el.getBoundingClientRect();
			const inside = [r.top + 2, r.bottom - 2].flatMap((y) =>
				[r.left + 2, r.right - 2].map((x) => el.contains(document.elementFromPoint(x, y)))
			);
			const others = [...document.querySelectorAll('main :is(button, a[href], select, summary, input, label)')].filter((o) => {
				const b = o.getBoundingClientRect();
				return o !== el && b.left < r.right - 0.5 && b.right > r.left + 0.5 && b.top < r.bottom - 0.5 && b.bottom > r.top + 0.5;
			});
			if (others.length) return `overlaps ${others.map((o) => o.getAttribute('aria-label') ?? o.textContent?.trim())}`;
			return r.width < 44 || r.height < 44 || inside.includes(false) ? `${r.width}x${r.height} ${inside}` : '';
		});
		expect(`${await badge.getAttribute('aria-label')}: ${missed}`).toMatch(/: $/);
		const before = await layout();
		await badge.tap();
		await expect(badge).toHaveAttribute('aria-expanded', 'true');
		await expect(bubble).toHaveCount(1);
		const box = (await bubble.boundingBox())!;
		expect(box.x).toBeGreaterThanOrEqual(0);
		expect(box.y).toBeGreaterThanOrEqual(0);
		expect(box.x + box.width).toBeLessThanOrEqual(width);
		expect(box.y + box.height).toBeLessThanOrEqual(height);
		expect(await layout()).toEqual(before);
		await badge.tap();
		await expect(bubble).toHaveCount(0);
	}
}

for (const size of SIZES) {
	test.describe(`phone ${size.name}`, () => {
		test.use({
			viewport: { width: size.width, height: size.height }
		});

		test('landing, rooms and rules fit the screen and have big enough targets', async ({ page }) => {
			for (const path of ['./', './play', './rules', './party/6f9619ff-8b86-4d01-b42d-00cf4fc964ff']) {
				await page.goto(path);
				await expect(page.locator('main')).toBeVisible();
				await noSidewaysScroll(page);
				expect(await smallTargets(page), `small targets on ${path}`).toEqual([]);
				// The sticky header stays at two rows, not three, so it doesn't eat the screen.
				const header = (await page.locator('header.nav').boundingBox())!;
				expect(header.height, `header height on ${path}`).toBeLessThan(150);
			}
		});

		test('replays, the simulator and the room lobby fit the screen', async ({ page }) => {
			for (const path of ['./replay', './simulate', './lab?scene=lobby']) {
				await page.goto(path);
				await expect(page.locator('main')).toBeVisible();
				await page.waitForLoadState('networkidle');
				await noSidewaysScroll(page);
			}
			await page.goto('./lab?scene=lobby');
			await expect(page.locator('.slots .nm').first()).toBeVisible();
			// A long name stays on one line, even beside the host's buttons.
			const heights = await page
				.locator('.slots .nm')
				.evaluateAll((names) => names.map((el) => el.getBoundingClientRect().height));
			expect(Math.max(...heights)).toBeLessThan(30);
			await page.goto('./replay');
			await page.getByTestId('replay-file').setInputFiles('fixtures/replays/2/heuristic-2p-introductory.json');
			await expect(page.getByRole('region', { name: 'Replay controls' })).toBeVisible();
			await noSidewaysScroll(page);
			await page.goto('./replay?seed=18446744073709551615&difficulty=Introductory&lineup=heuristic,heuristic');
			await expect(page.getByTestId('replay-sim-seed')).toBeVisible();
			await noSidewaysScroll(page);
		});

		test('the account header fits next to the nav', async ({ page }) => {
			await page.route('**/api/meta', (route) =>
				route.fulfill({
					json: {
						min_players: 2,
						max_players: 4,
						difficulties: ['Introductory'],
						accounts: { rated_rooms: false }
					}
				})
			);
			await page.route('**/accounts/v1/**', (route) =>
				route.fulfill({ json: { account: null } })
			);
			for (const path of ['./', './play', './replay']) {
				await page.goto(path);
				const header = page.locator('header.nav accounts-header');
				await expect(header).toBeVisible();
				await expect(header.getByText('Sign in', { exact: true })).toBeAttached();
				await noSidewaysScroll(page);
			}
		});

		test('local setup fits and its start button is tappable', async ({ page }) => {
			await page.goto('./');
			await page.getByRole('link', { name: /local pass-and-play/i }).click();
			const deal = page.getByRole('button', { name: /deal the cards/i });
			await expect(deal).toBeVisible();
			await noSidewaysScroll(page);
			expect(await smallTargets(page)).toEqual([]);
			expect(await isTappable(deal)).toBe(true);
		});

		test('bots show their name and badge in setup and during play', async ({ page }) => {
			await useFixedSeed(page, 31);
			await page.goto('./');
			await page.getByRole('link', { name: /local pass-and-play/i }).click();
			await page.getByRole('radio', { name: '4', exact: true }).click();
			await page.getByLabel('Name for seat 1').fill('leo');
			for (const seat of [2, 3, 4]) await page.getByLabel(`Who plays seat ${seat}`).selectOption('heuristic');
			await expect(page.getByLabel('Name for seat 3')).toHaveAttribute('placeholder', 'Zoe');
			// The name field keeps room to read and type a name beside the player select.
			const nameWidths = await page
				.locator('.seat input[type="text"]')
				.evaluateAll((inputs) => inputs.map((el) => el.getBoundingClientRect().width));
			expect(Math.min(...nameWidths)).toBeGreaterThanOrEqual(110);
			await page.getByTestId('role-choice-toggle').check();
			await noSidewaysScroll(page);
			await badgesWork(page, 6);
			await page.getByTestId('role-choice-toggle').uncheck();
			await page.getByRole('button', { name: /deal the cards/i }).click();
			const seats = page.getByRole('region', { name: 'Players' }).getByRole('listitem');
			await expect(seats.locator('.who strong')).toHaveText(['leo', 'Mia', 'Zoe', 'Max']);
			// This seed starts with the person, so no bot moves the board meanwhile.
			await expect(seats.first().getByText('Turn', { exact: true })).toBeVisible();
			await expect(seats.getByTestId('bot-badge')).toHaveText(Array(3).fill('Bot'));
			await expect(seats.getByText('Heuristic')).toHaveCount(0);
			await noSidewaysScroll(page);
			await badgesWork(page, 3, seats);
		});

		test('a bot in the lobby and a bot standing in for a player explain themselves', async ({ page }) => {
			await page.goto('./lab?scene=lobby');
			await badgesWork(page, 1);
			const room = await installFakeRoom(page);
			room.standIn = true;
			await enterFakeRoom(page);
			const seats = page.getByRole('region', { name: 'Players' });
			await badgesWork(page, 1, seats);
			const badge = seats.getByRole('button', { name: 'Friend is away, a bot is playing: Planner' });
			await badge.tap();
			await expect(page.getByTestId('bot-bubble')).toContainText('Playing for Friend while they are away.');
		});

		test('the bot badge in a replay opens on the screen', async ({ page }) => {
			await page.goto('./replay?seed=7&difficulty=Introductory&lineup=heuristic,heuristic');
			await page.getByTestId('replay-next').tap();
			await badgesWork(page, 4);
		});

		test('the board, its map controls and the action bar work by touch', async ({ page }) => {
			await startLocalGame(page, { seed: 31 });
			await setMotion(page, 'reduced');
			await noSidewaysScroll(page);
			expect(await smallTargets(page)).toEqual([]);

			const actions = page.getByRole('region', { name: 'Actions' });
			await expect(actions).toBeVisible();
			for (const b of await actions.getByRole('button', { disabled: false }).all()) {
				expect(await isTappable(b)).toBe(true);
			}

			// Every projection can be chosen by tapping, and none of them widens the page.
			for (const name of ['Mercator', 'Equal Earth', 'Globe', 'Classic']) {
				await page.getByRole('radio', { name }).tap();
				await expect(page.getByRole('radio', { name })).toHaveAttribute('aria-checked', 'true');
				await noSidewaysScroll(page);
			}
		});

		test('the planning panel, with Undo and the Reset confirm open, fits and is tappable', async ({ page }) => {
			await startLocalGame(page, { seed: 31 });
			await setMotion(page, 'reduced');
			const actions = page.getByRole('region', { name: 'Actions' });
			await actions.getByRole('button', { name: 'Move…' }).tap();
			const dialog = page.getByRole('dialog');
			await dialog.getByRole('button', { name: /drive or ferry|^Drive/i }).first().tap();
			await expect(actions.getByText(/3 actions left/)).toBeVisible();
			await actions.getByRole('button', { name: /^Reset to/ }).tap();
			await expect(actions.getByText('Reset turn?')).toBeVisible();
			await noSidewaysScroll(page);
			expect(await smallTargets(page)).toEqual([]);
			for (const name of ['Confirm', 'Keep plan']) {
				expect(await isTappable(actions.getByRole('button', { name }))).toBe(true);
			}
			await actions.getByRole('button', { name: 'Keep plan' }).tap();
			expect(await isTappable(actions.getByRole('button', { name: /^Undo/ }))).toBe(true);
		});

		test('a dialog fits the viewport and can be closed with a finger', async ({ page }) => {
			await startLocalGame(page, { seed: 31 });
			await page.getByRole('button', { name: 'Move…' }).tap();
			const dialog = page.getByRole('dialog');
			await expect(dialog).toBeVisible();
			const box = await dialog.boundingBox();
			expect(box).not.toBeNull();
			expect(box!.width).toBeLessThanOrEqual(size.width);
			expect(box!.height).toBeLessThanOrEqual(size.height);
			expect(await smallTargets(page)).toEqual([]);
			await dialog.getByRole('button', { name: 'Close dialog' }).tap();
			await expect(dialog).toBeHidden();
		});
	});
}

test.describe('phone offline and update UI', () => {
	test.use({ viewport: { width: 360, height: 740 } });

	test('the offline banner fits, wraps and does not push the page sideways', async ({ page, context }) => {
		await page.goto('./');
		await page.waitForLoadState('networkidle');
		await context.setOffline(true);
		const banner = page.getByTestId('offline-banner');
		await expect(banner).toBeVisible();
		await noSidewaysScroll(page);
		const box = await banner.boundingBox();
		expect(box!.width).toBeLessThanOrEqual(360);
		await context.setOffline(false);
		await expect(banner).toHaveCount(0);
	});

	test('with reduced motion the banner appears without running animations', async ({ page, context }) => {
		await page.emulateMedia({ reducedMotion: 'reduce' });
		await page.goto('./');
		await setMotion(page, 'reduced');
		await context.setOffline(true);
		await expect(page.getByTestId('offline-banner')).toBeVisible();
		await page.waitForTimeout(400);
		const running = (await activeAnimations(page)).filter((a) => /offline|banner|update|install/i.test(a));
		expect(running).toEqual([]);
	});

	test('the room entry screen disables creating a room while offline', async ({ page, context }) => {
		await page.goto('./play');
		await expect(page.getByRole('button', { name: /create a room/i })).toBeVisible();
		await page.waitForLoadState('networkidle');
		await context.setOffline(true);
		await expect(page.getByTestId('entry-offline')).toBeVisible();
		await expect(page.getByRole('button', { name: /create a room/i })).toBeDisabled();
		await noSidewaysScroll(page);
	});
});
