import { mkdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test, type Page } from '@playwright/test';
import { DEVICES, type DeviceName } from './devices';
import { stubMeta } from './fixtures';
import {
	finishTurn,
	labRoot,
	openScene,
	setMotion,
	setTheme,
	startLocalGame,
	turnNumber,
	type SceneName
} from './helpers';

/**
 * `pnpm capture`: one folder of PNGs (`<device>-<NN>-<name>.png`) and videos per device
 * (`<device>-turn.webm`, `<device>-projections.webm`). Everything is driven through `/lab` scenes or
 * the real UI, against the same dev server the e2e suite uses.
 */
const OUT_DIR = process.env.VISUALS_DIR
	? path.resolve(process.env.VISUALS_DIR)
	: fileURLToPath(new URL('../.captures', import.meta.url));

/** How long after an event batch lands the shot is taken, for scenes whose effect is the point. */
const MID_ANIMATION_MS = {
	outbreak: 650,
	epidemic: 900,
	cure: 700,
	eradicated: 800
} as const;
/** Scenes that end the game: the result card appears after the finale; this lets its entrance finish. */
const FINALE_SETTLE_MS = 1200;
const ENDING_SCENES: ReadonlySet<SceneName> = new Set(['won', 'lost-outbreaks', 'lost-cubes', 'lost-deck']);
/** Shots of a still scene wait this long for fonts and entrance transitions. */
const STILL_SETTLE_MS = 600;

/** Full-page shots show everything a phone has to scroll through; the desktop layout fits a screen. */
const FULL_PAGE: Record<DeviceName, boolean> = { desktop: false, mobile: true };

const VIDEO_SIZE: Record<DeviceName, { width: number; height: number }> = {
	desktop: { width: 1280, height: 800 },
	mobile: { width: 412, height: 915 }
};

/** Seed 6 with three players: a drive to Washington, then three treatments, are always possible. */
const VIDEO_SEED = 6;
/** Pause between the steps of the recorded turn. */
const BEAT_MS = 900;
/** Time left at the end of the turn to watch the infection cards come out. */
const INFECTION_WATCH_MS = 3500;

mkdirSync(OUT_DIR, { recursive: true });

type LabWindow = { __lab: { replay(): void } };

/** The four maps, in the order the selector offers them (`<NN>-proj-<id>.png`). */
const PROJECTION_SHOTS = [
	['16', 'classic', 'Classic'],
	['17', 'mercator', 'Mercator'],
	['18', 'equal-earth', 'Equal Earth'],
	['19', 'globe', 'Globe']
] as const;

async function chooseProjection(page: Page, label: string) {
	await page
		.getByRole('radiogroup', { name: 'Map projection' })
		.getByRole('radio', { name: label, exact: true })
		.click();
}

async function stillSettle(page: Page, ms = STILL_SETTLE_MS) {
	await page.evaluate(() => document.fonts.ready);
	await page.waitForTimeout(ms);
}

/** Run a scene's events from its "before" state, like the Replay button does (the toolbar is hidden). */
async function replayHeadless(page: Page, scene: SceneName) {
	const root = labRoot(page, scene);
	const before = Number(await root.getAttribute('data-lab-plays'));
	await page.evaluate(() => (window as unknown as LabWindow).__lab.replay());
	await expect(root).toHaveAttribute('data-lab-plays', String(before + 1));
	await expect(root).toHaveAttribute('data-lab-phase', 'final');
}

for (const device of ['desktop', 'mobile'] as const) {
	const profile = DEVICES[device];
	const browserOptions = { ...profile, colorScheme: 'dark' as const };

	test(`screenshots (${device})`, async ({ browser, baseURL }) => {
		test.setTimeout(240_000);
		const context = await browser.newContext({ ...browserOptions, baseURL });
		await stubMeta(context);
		const page = await context.newPage();
		const errors: string[] = [];
		page.on('pageerror', (error) => errors.push(`pageerror: ${error.message}`));
		page.on('console', (message) => {
			if (message.type() === 'error') errors.push(`console.error: ${message.text()}`);
		});

		const shot = async (nn: string, name: string, fullPage = FULL_PAGE[device]) => {
			await page.screenshot({ path: path.join(OUT_DIR, `${device}-${nn}-${name}.png`), fullPage });
		};

		await openScene(page, 'lobby', { clean: true });
		await stillSettle(page);
		await shot('01', 'lobby');

		await openScene(page, 'local-setup', { clean: true });
		await stillSettle(page);
		await shot('02', 'local-setup');

		await openScene(page, 'board', { clean: true });
		await stillSettle(page);
		await shot('03', 'board');

		await openScene(page, 'hand', { clean: true });
		await stillSettle(page);
		await shot('04', 'hand');

		const events: ReadonlyArray<readonly [string, string, SceneName]> = [
			['05', 'outbreak', 'outbreak'],
			['06', 'epidemic', 'epidemic'],
			['07', 'cure', 'cure'],
			['08', 'eradicated', 'eradicated'],
			['09', 'won', 'won'],
			['10', 'lost-outbreaks', 'lost-outbreaks'],
			['11', 'lost-cubes', 'lost-cubes'],
			['12', 'lost-deck', 'lost-deck']
		];
		for (const [nn, name, scene] of events) {
			await openScene(page, scene, { clean: true });
			await stillSettle(page, 300);
			await replayHeadless(page, scene);
			const midAnimation = MID_ANIMATION_MS[scene as keyof typeof MID_ANIMATION_MS];
			if (ENDING_SCENES.has(scene)) {
				await expect(page.getByRole('region', { name: 'Game result' })).toBeVisible({ timeout: 15_000 });
			}
			await page.waitForTimeout(midAnimation ?? FINALE_SETTLE_MS);
			// Effects and results sit at the top of the page, so these stay viewport-sized on a phone.
			await shot(nn, name, false);
		}

		await openScene(page, 'board', { clean: true });
		await setTheme(page, 'Light');
		await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
		await stillSettle(page);
		await shot('13', 'board-light');
		await setTheme(page, 'Dark');
		await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');

		await setMotion(page, 'reduced');
		await stillSettle(page);
		await shot('14', 'board-reduced-motion');
		await setMotion(page, 'auto');

		// Not a lab scene: the real landing page, which has no game to stage.
		await page.goto('/');
		await expect(page.getByRole('link', { name: /local pass-and-play/i })).toBeVisible();
		await stillSettle(page);
		await shot('15', 'landing');

		await context.close();
		expect(errors, 'the pages should not log errors while being captured').toEqual([]);
	});

	test(`projection screenshots (${device})`, async ({ browser, baseURL }) => {
		test.setTimeout(240_000);
		const context = await browser.newContext({ ...browserOptions, baseURL });
		await stubMeta(context);
		const page = await context.newPage();
		const errors: string[] = [];
		page.on('pageerror', (error) => errors.push(`pageerror: ${error.message}`));
		page.on('console', (message) => {
			if (message.type() === 'error') errors.push(`console.error: ${message.text()}`);
		});
		const shot = async (nn: string, name: string) => {
			// Viewport-sized on both devices: the map is the subject, not the long mobile page below it.
			await page.screenshot({ path: path.join(OUT_DIR, `${device}-${nn}-${name}.png`) });
		};

		await openScene(page, 'board', { clean: true });
		for (const [nn, id, label] of PROJECTION_SHOTS) {
			await chooseProjection(page, label);
			await expect(page.locator('.stage')).toHaveAttribute('data-projection', id);
			await stillSettle(page);
			await shot(nn, `proj-${id}`);
		}

		// An outbreak on the globe: the director turns the sphere to the city, then the ripple spreads.
		await openScene(page, 'outbreak', { clean: true });
		await chooseProjection(page, 'Globe');
		await stillSettle(page, 300);
		await replayHeadless(page, 'outbreak');
		await page.waitForTimeout(MID_ANIMATION_MS.outbreak);
		await shot('20', 'proj-globe-outbreak');

		// A cure on Equal Earth, to show the effects riding on another flat map.
		await openScene(page, 'cure', { clean: true });
		await chooseProjection(page, 'Equal Earth');
		await stillSettle(page, 300);
		await replayHeadless(page, 'cure');
		await page.waitForTimeout(MID_ANIMATION_MS.cure);
		await shot('21', 'proj-equal-earth-cure');

		await openScene(page, 'board', { clean: true });
		await setTheme(page, 'Light');
		await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
		for (const [nn, id, label] of [
			['22', 'mercator', 'Mercator'],
			['23', 'globe', 'Globe']
		] as const) {
			await chooseProjection(page, label);
			await expect(page.locator('.stage')).toHaveAttribute('data-projection', id);
			await stillSettle(page);
			await shot(nn, `proj-${id}-light`);
		}

		await context.close();
		expect(errors, 'the pages should not log errors while being captured').toEqual([]);
	});

	test(`projection tour video (${device})`, async ({ browser, baseURL }, testInfo) => {
		test.setTimeout(180_000);
		const context = await browser.newContext({
			...browserOptions,
			baseURL,
			recordVideo: { dir: testInfo.outputPath('video'), size: VIDEO_SIZE[device] }
		});
		await stubMeta(context);
		const page = await context.newPage();
		const errors: string[] = [];
		page.on('pageerror', (error) => errors.push(`pageerror: ${error.message}`));
		page.on('console', (message) => {
			if (message.type() === 'error') errors.push(`console.error: ${message.text()}`);
		});
		const started = Date.now();

		await openScene(page, 'board', { clean: true });
		await stillSettle(page, 1500);
		for (const [, id, label] of PROJECTION_SHOTS) {
			await chooseProjection(page, label);
			await expect(page.locator('.stage')).toHaveAttribute('data-projection', id);
			await page.waitForTimeout(1800);
		}

		// On the globe: drag it around, then turn back to the pawn.
		const stage = page.locator('.stage');
		await stage.scrollIntoViewIfNeeded();
		const box = (await stage.boundingBox())!;
		const cx = box.x + box.width / 2;
		const cy = box.y + Math.min(box.height, 700) / 2;
		await page.mouse.move(cx - 90, cy);
		await page.mouse.down();
		await page.mouse.move(cx + 90, cy + 20, { steps: 28 });
		await page.mouse.up();
		await page.waitForTimeout(900);
		await page.mouse.move(cx + 60, cy + 10);
		await page.mouse.down();
		await page.mouse.move(cx - 120, cy - 10, { steps: 28 });
		await page.mouse.up();
		await page.waitForTimeout(900);
		await page.getByRole('button', { name: 'Find pawn' }).click();
		await page.waitForTimeout(2200);

		const seconds = (Date.now() - started) / 1000;
		const video = page.video();
		await context.close();
		await video?.saveAs(path.join(OUT_DIR, `${device}-projections.webm`));
		await video?.delete();
		testInfo.annotations.push({ type: 'video length', description: `${seconds.toFixed(1)} s` });
		console.log(`${device}-projections.webm: about ${seconds.toFixed(1)} s`);
		expect(errors, 'the pages should not log errors during the tour').toEqual([]);
	});

	test(`turn video (${device})`, async ({ browser, baseURL }, testInfo) => {
		test.setTimeout(180_000);
		const context = await browser.newContext({
			...browserOptions,
			baseURL,
			recordVideo: { dir: testInfo.outputPath('video'), size: VIDEO_SIZE[device] }
		});
		await stubMeta(context);
		const page = await context.newPage();
		const errors: string[] = [];
		page.on('pageerror', (error) => errors.push(`pageerror: ${error.message}`));
		page.on('console', (message) => {
			if (message.type() === 'error') errors.push(`console.error: ${message.text()}`);
		});
		const pause = (ms = BEAT_MS) => page.waitForTimeout(ms);
		const started = Date.now();

		await startLocalGame(page, { players: 3, difficulty: 'Introductory', seed: VIDEO_SEED, beat: BEAT_MS });
		const actions = page.getByRole('region', { name: 'Actions' });
		await expect(actions.getByText(/4 actions left/)).toBeVisible();
		const turn = await turnNumber(page);
		await pause(2200);

		await actions.getByRole('button', { name: 'Move…' }).click();
		const dialog = page.getByRole('dialog');
		await pause();
		await dialog.getByRole('searchbox', { name: /find a city/i }).pressSequentially('Washington', { delay: 90 });
		await pause();
		await dialog.getByRole('button', { name: /drive or ferry/i }).click();
		await expect(dialog).toBeHidden();
		await expect(actions.getByText(/3 actions left/)).toBeVisible();
		await pause(1800);

		for (let left = 2; left >= 0; left--) {
			await actions.getByRole('button', { name: /^Treat .*cubes? here/ }).click();
			if (left > 0) await expect(actions.getByText(new RegExp(`${left} actions? left`))).toBeVisible();
			else await expect(actions.getByRole('button', { name: 'End turn' })).toBeVisible();
			await pause(1100);
		}

		await actions.getByRole('button', { name: 'End turn' }).click();
		await pause(1500);
		await finishTurn(page, turn);
		await pause(INFECTION_WATCH_MS);

		const seconds = (Date.now() - started) / 1000;
		const video = page.video();
		await context.close();
		await video?.saveAs(path.join(OUT_DIR, `${device}-turn.webm`));
		await video?.delete();
		testInfo.annotations.push({ type: 'video length', description: `${seconds.toFixed(1)} s` });
		console.log(`${device}-turn.webm: about ${seconds.toFixed(1)} s`);
		expect(errors, 'the game should not log errors during the turn').toEqual([]);
	});
}
