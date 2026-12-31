import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { enterFakeRoom, installFakeRoom } from './fake-room';
import { endTurn } from './helpers';

// The seat is remembered on this device: a fresh tab or a later visit offers "Rejoin as <name>"
// and only connects when it is pressed. One tab at a time holds the seat; the one that lost it
// stops instead of fighting back. The room server is faked (see fake-room.ts) on the whole
// browser context, so every tab talks to the same room.

const REMEMBERED = 'pandemic:remembered-seats';
const SESSION = 'pandemic:online-session';

const stored = (page: Page, area: 'localStorage' | 'sessionStorage', key: string) =>
	page.evaluate(([a, k]) => window[a as 'localStorage'].getItem(k), [area, key]);

const board = (page: Page) => page.getByRole('group', { name: /World map/i });
const endTurnScope = (page: Page) => page.getByRole('region', { name: 'Actions' });

test.describe('remembered online seat', () => {
	test('a fresh tab offers the seat and rejoins it only when asked, at the current revision', async ({ page, context }) => {
		const room = await installFakeRoom(context);
		await enterFakeRoom(page);
		expect(await stored(page, 'localStorage', REMEMBERED)).toContain('"code":"ABCD"');
		await page.close();

		// The room moves on while the player is away.
		room.bumpSilently();
		const tab = await context.newPage();
		await tab.goto('./play/ABCD');
		const card = tab.getByTestId('remembered-seat');
		await expect(card).toContainText('ABCD');
		await expect(card.getByRole('button', { name: 'Rejoin as Tester' })).toBeVisible();
		await tab.waitForTimeout(1500);
		expect(room.connections, 'no socket before the explicit choice').toBe(1);
		expect(await stored(tab, 'sessionStorage', SESSION)).toBeNull();

		await card.getByRole('button', { name: 'Rejoin as Tester' }).click();
		await board(tab).waitFor();
		expect(room.connections).toBe(2);
		expect(tab.url()).toMatch(/\/play\/ABCD$/);
		expect(tab.url()).not.toContain('tok');

		// Same seat (it holds the turn) and the room's current revision: the action is accepted.
		const before = room.rev();
		await endTurn(endTurnScope(tab));
		await expect.poll(() => room.rev()).toBe(before + 1);
		expect(room.received.at(-1)).toMatchObject({ type: 'Action', rev: before, action: { type: 'EndActions' } });
		await tab.close();
	});

	test('a reload still reconnects automatically', async ({ page, context }) => {
		const room = await installFakeRoom(context);
		await enterFakeRoom(page);
		await page.reload();
		await board(page).waitFor();
		await expect(page.getByTestId('remembered-seat')).toHaveCount(0);
		expect(room.connections).toBe(2);
	});

	test('two tabs hand the seat over once, without fighting', async ({ page, context }) => {
		const room = await installFakeRoom(context);
		await enterFakeRoom(page);
		const second = await context.newPage();
		await second.goto('./play/ABCD');
		await second.getByRole('button', { name: 'Rejoin as Tester' }).click();
		await board(second).waitFor();

		const replaced = page.getByTestId('seat-replaced');
		await expect(replaced).toBeVisible();
		// Waking the old tab (focus, network back) must not reconnect it.
		await page.evaluate(() => {
			document.dispatchEvent(new Event('visibilitychange'));
			window.dispatchEvent(new Event('online'));
		});
		await page.waitForTimeout(5000);
		expect(room.connections).toBe(2);
		await expect(replaced).toBeVisible();
		await expect(second.getByTestId('disconnected-banner')).toHaveCount(0);
		expect(await stored(page, 'sessionStorage', SESSION)).toBeNull();

		// Taking it back is explicit too, and the other tab then stops.
		await replaced.getByRole('button', { name: 'Use it here' }).click();
		await board(page).waitFor();
		await expect(second.getByTestId('seat-replaced')).toBeVisible();
		await page.waitForTimeout(5000);
		expect(room.connections).toBe(3);
		await expect(page.getByTestId('disconnected-banner')).toHaveCount(0);
		await second.close();
	});

	test('a room that is gone is reported and its remembered seat discarded', async ({ page, context }) => {
		const room = await installFakeRoom(context);
		await enterFakeRoom(page);
		await page.close();

		room.gone = true;
		const tab = await context.newPage();
		await tab.goto('./play/ABCD');
		await tab.getByRole('button', { name: 'Rejoin as Tester' }).click();
		await expect(tab.getByTestId('resume-error')).toContainText(/ABCD no longer exists/);
		await expect(tab.getByTestId('remembered-seat')).toHaveCount(0);
		expect(await stored(tab, 'localStorage', REMEMBERED)).toBeNull();
		expect(room.connections).toBe(1);
		await tab.close();
	});

	test('a room that disappears mid-game ends the session and forgets the seat', async ({ page, context, browserErrors }) => {
		const room = await installFakeRoom(context);
		await enterFakeRoom(page);
		room.gone = true;
		room.drop();
		await expect(page.getByText(/This room no longer exists/)).toBeVisible();
		expect(await stored(page, 'localStorage', REMEMBERED)).toBeNull();
		// The 404 from the existence check is expected here.
		const expected = (e: string) => /status of 404/.test(e);
		browserErrors.splice(0, browserErrors.length, ...browserErrors.filter((e) => !expected(e)));
	});

	test('Forget and Leave drop the remembered seat', async ({ page, context }) => {
		await installFakeRoom(context);
		await enterFakeRoom(page);
		const tab = await context.newPage();
		await tab.goto('./play');
		await tab.getByTestId('remembered-seat').getByRole('button', { name: 'Forget' }).click();
		await expect(tab.getByTestId('remembered-seat')).toHaveCount(0);
		expect(await stored(tab, 'localStorage', REMEMBERED)).toBeNull();
		await tab.close();

		// Playing on re-remembers the seat; leaving deliberately forgets it again.
		await page.reload();
		await board(page).waitFor();
		expect(await stored(page, 'localStorage', REMEMBERED)).toContain('"code":"ABCD"');
		await page.getByRole('button', { name: 'Leave', exact: true }).click();
		await page.getByRole('dialog').getByRole('button', { name: 'Leave room' }).click();
		await expect(page.getByRole('heading', { name: 'Play online' })).toBeVisible();
		await expect(page.getByRole('dialog')).toHaveCount(0);
		await expect(page.getByTestId('remembered-seat')).toHaveCount(0);
		expect(await stored(page, 'localStorage', REMEMBERED)).toBeNull();
		expect(await stored(page, 'sessionStorage', SESSION)).toBeNull();
	});

	test('confirming Back to lobby runs the action and closes the dialog', async ({ page, context }) => {
		const room = await installFakeRoom(context);
		await enterFakeRoom(page);
		await page.getByRole('button', { name: 'Back to lobby' }).click();
		const dialog = page.getByRole('dialog');
		await dialog.getByRole('button', { name: 'Return to lobby' }).click();
		await expect(dialog).toHaveCount(0);
		await expect.poll(() => room.received.map((m) => m.type)).toContain('ReturnToLobby');
	});
});
