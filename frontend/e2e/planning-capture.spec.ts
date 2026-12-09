import { mkdirSync } from 'node:fs';
import path from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import { DEVICES, type DeviceName } from './devices';
import { enterFakeRoom, installFakeRoom } from './fake-room';
import { openScene, revealIfHandoff, startLocalGame } from './helpers';

/**
 * `pnpm capture` evidence for turn planning: `<device>-planning-NN-<name>.png` and
 * `<device>-planning.webm`, written to $VISUALS_DIR (or .captures/).
 */
const OUT_DIR = process.env.VISUALS_DIR
	? path.resolve(process.env.VISUALS_DIR)
	: path.resolve('.captures');
mkdirSync(OUT_DIR, { recursive: true });

const SEED = 6;
const BEAT = 900;
const FULL_PAGE: Record<DeviceName, boolean> = { desktop: false, mobile: true };
const VIDEO_SIZE = { desktop: { width: 1280, height: 800 }, mobile: { width: 412, height: 915 } };

async function drive(page: Page) {
	const actions = page.getByRole('region', { name: 'Actions' });
	await actions.getByRole('button', { name: 'Move…' }).click();
	const dialog = page.getByRole('dialog');
	await dialog.getByRole('searchbox', { name: /find a city/i }).fill('Washington');
	await dialog.getByRole('button', { name: /drive or ferry/i }).click();
	await expect(dialog).toBeHidden();
}

for (const device of ['desktop', 'mobile'] as const) {
	const options = { ...DEVICES[device], colorScheme: 'dark' as const };

	test(`planning screenshots (${device})`, async ({ browser, baseURL }) => {
		test.setTimeout(240_000);
		const context = await browser.newContext({ ...options, baseURL });
		const page = await context.newPage();
		const shot = (nn: string, name: string) => shotOn(page, nn, name);
		const shotOn = async (pg: Page, nn: string, name: string) => {
			await pg.evaluate(() => document.fonts.ready);
			await pg.waitForTimeout(500);
			await pg.screenshot({ path: path.join(OUT_DIR, `${device}-planning-${nn}-${name}.png`), fullPage: FULL_PAGE[device] });
		};
		const actions = page.getByRole('region', { name: 'Actions' });

		await startLocalGame(page, { players: 3, seed: SEED });
		await page.waitForTimeout(800);
		await shot('04', 'disabled-reasons');
		await drive(page);
		for (let left = 2; left >= 0; left--) {
			await actions.getByRole('button', { name: /^Treat .*cubes? here/ }).click();
			await expect(actions.getByText(new RegExp(`${left} actions? left`))).toBeVisible();
		}
		await page.waitForTimeout(1500);
		await shot('01', 'after-4th-action');
		await actions.getByRole('button', { name: /^Undo/ }).focus();
		await shot('02', 'undo-step-label');
		await actions.getByRole('button', { name: /^Reset to/ }).click();
		await shot('03', 'reset-confirm');
		await actions.getByRole('button', { name: 'Keep plan' }).click();
		await context.close();

		const ctx3 = await browser.newContext({ ...options, baseURL });
		const p3 = await ctx3.newPage();
		await startLocalGame(p3, { players: 2, seed: 31 });
		await p3.getByRole('region', { name: 'Actions' }).getByRole('button', { name: 'End turn' }).click();
		await p3.waitForTimeout(450);
		await p3.screenshot({ path: path.join(OUT_DIR, `${device}-planning-08-after-commit.png`), fullPage: FULL_PAGE[device] });
		await ctx3.close();

		const ctx1 = await browser.newContext({ ...options, baseURL });
		const page1 = await ctx1.newPage();
		await openScene(page1, 'forecast-barrier');
		await shotOn(page1, '05', 'forecast-barrier');
		await openScene(page1, 'victory-pending');
		await shotOn(page1, '06', 'claim-victory');
		await ctx1.close();

		const ctx2 = await browser.newContext({ ...options, baseURL });
		const p2 = await ctx2.newPage();
		const room = await installFakeRoom(p2, 4);
		await enterFakeRoom(p2);
		room.teammate({ type: 'PlayEvent', play: { type: 'OneQuietNight' }, source: 'Hand' });
		await expect(p2.getByRole('button', { name: /^Undo: .*quiet night/i })).toBeVisible();
		await p2.waitForTimeout(1200);
		await p2.evaluate(() => document.fonts.ready);
		await p2.screenshot({ path: path.join(OUT_DIR, `${device}-planning-07-teammate-event-undo.png`), fullPage: FULL_PAGE[device] });
		await ctx2.close();
	});

	test(`planning video (${device})`, async ({ browser, baseURL }, testInfo) => {
		test.setTimeout(180_000);
		const context = await browser.newContext({
			...options,
			baseURL,
			recordVideo: { dir: testInfo.outputPath('video'), size: VIDEO_SIZE[device] }
		});
		const page = await context.newPage();
		const pause = (ms = BEAT) => page.waitForTimeout(ms);
		await startLocalGame(page, { players: 3, seed: SEED, beat: BEAT });
		const actions = page.getByRole('region', { name: 'Actions' });
		await pause(1500);
		await drive(page);
		await expect(actions.getByText(/3 actions left/)).toBeVisible();
		await pause(1500);
		await actions.getByRole('button', { name: /^Treat .*cubes? here/ }).click();
		await pause(1500);
		await actions.getByRole('button', { name: /^Undo/ }).click();
		await pause(1800);
		await actions.getByRole('button', { name: /^Reset to/ }).click();
		await pause(1800);
		await actions.getByRole('button', { name: 'Confirm' }).click();
		await expect(actions.getByText(/4 actions left/)).toBeVisible();
		await pause(1800);
		await drive(page);
		await pause(1200);
		for (let left = 2; left >= 0; left--) {
			await actions.getByRole('button', { name: /^Treat .*cubes? here/ }).click();
			await pause(900);
		}
		await actions.getByRole('button', { name: 'End turn' }).click();
		await pause(3500);
		await revealIfHandoff(page);
		const video = page.video();
		await context.close();
		await video?.saveAs(path.join(OUT_DIR, `${device}-planning.webm`));
		await video?.delete();
	});
}
