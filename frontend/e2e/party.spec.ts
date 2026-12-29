import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { installFakeRoom } from './fake-room';

// Party links: the page finds a name, takes a seat and hands over to the normal room page. The
// room server is faked (see fake-room.ts).

const PARTY = '6f9619ff-8b86-4d01-b42d-00cf4fc964ff';
const board = (page: Page) => page.getByRole('group', { name: /World map/i });

/** Answers the party endpoint and the check for a held seat; returns the names that joined. */
async function installParty(page: Page, seat: { held: boolean; onjoin?: () => void } = { held: true }): Promise<string[]> {
	const names: string[] = [];
	await page.route('**/api/party/*', (route) => {
		names.push(route.request().postDataJSON().player_name);
		seat.onjoin?.();
		return route.fulfill({ json: { room_code: 'ABCD', session_token: 'tok', player_index: 0, created: true } });
	});
	await page.route('**/api/rooms/ABCD/ws?*', (route) => route.fulfill({ status: seat.held ? 400 : 401, body: '' }));
	return names;
}

/** The held-seat check and refused joins answer 4xx, which the browser logs. */
function allowRefusals(errors: string[]) {
	errors.splice(0, errors.length, ...errors.filter((e) => !/status of 40[01]/.test(e)));
}

/** Playwright pages are always visible, so pretend. */
const setVisibility = (page: Page, state: 'hidden' | 'visible') =>
	page.evaluate((s) => {
		Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => s });
		document.dispatchEvent(new Event('visibilitychange'));
	}, state);

test.describe('party links', () => {
	test('the name in the link joins at once, and opening the link again keeps the seat', async ({ page, browserErrors }) => {
		const room = await installFakeRoom(page);
		const names = await installParty(page);
		await page.goto(`/party/${PARTY}#name=Tester`);
		await board(page).waitFor();
		expect(new URL(page.url()).pathname + new URL(page.url()).hash).toBe('/play/ABCD');

		await page.goto(`/party/${PARTY}#name=Tester`);
		await board(page).waitFor();
		expect(names).toEqual(['Tester']);
		expect(room.connections).toBe(2);
		allowRefusals(browserErrors);
	});

	test('a released seat is replaced by a new one', async ({ page, browserErrors }) => {
		await installFakeRoom(page);
		const seat = { held: true };
		const names = await installParty(page, seat);
		await page.goto(`/party/${PARTY}#name=Tester`);
		await board(page).waitFor();
		seat.held = false;
		await page.goto(`/party/${PARTY}`);
		await board(page).waitFor();
		expect(names).toEqual(['Tester', 'Tester']);
		allowRefusals(browserErrors);
	});

	test('without a name it asks for one, even when accounts never answers', async ({ page }) => {
		await installFakeRoom(page);
		const names = await installParty(page);
		await page.route('**/api/meta', (route) =>
			route.fulfill({ json: { accounts: { public_url: 'https://accounts.test', rated_rooms: false } } })
		);
		await page.route('https://accounts.test/**', (route) =>
			route.fulfill({ contentType: 'text/html', body: '<!doctype html>' })
		);
		await page.goto(`/party/${PARTY}`);
		await page.getByLabel('Your name').fill('Tester', { timeout: 5000 });
		expect(names).toEqual([]);
		await page.getByRole('button', { name: 'Join', exact: true }).click();
		await board(page).waitFor();
		expect(names).toEqual(['Tester']);
	});

	test('a started game says so and offers to watch', async ({ page, browserErrors }) => {
		await installFakeRoom(page);
		await page.route('**/api/party/*', (route) =>
			route.fulfill({ status: 400, headers: { 'x-room-code': 'ABCD' }, body: 'Game already started' })
		);
		await page.route('**/api/rooms/ABCD/spectate', (route) =>
			route.fulfill({ json: { session_token: 'tok', spectator_index: 0 } })
		);
		await page.goto(`/party/${PARTY}#name=Tester`);
		await expect(page.getByRole('alert')).toHaveText('Game already started.');
		await expect(page.getByRole('button', { name: 'Try again' })).toBeVisible();
		await expect(page.locator('main').getByRole('link', { name: 'All games' })).toHaveAttribute(
			'href',
			'https://accounts.danteb.com/'
		);
		await page.getByRole('button', { name: 'Watch' }).click();
		await board(page).waitFor();
		expect(new URL(page.url()).pathname).toBe('/play/ABCD');
		allowRefusals(browserErrors);
	});

	for (const away of ['hidden', 'offline'] as const) {
		test(`a player ${away} past the release is seated again on return`, async ({ page, context, browserErrors }) => {
			const room = await installFakeRoom(page);
			room.phase = 'lobby';
			// A released seat's socket is refused until the player has joined again.
			const seat = { held: true, onjoin: () => (seat.held = room.up = true) };
			const names = await installParty(page, seat);
			await page.goto(`/party/${PARTY}#name=Tester`);
			await expect(page.getByRole('region', { name: 'Players' })).toBeVisible();
			// Something else changed the last used name since; the seat's own name still wins.
			await page.evaluate(() => localStorage.setItem('pandemic:player-name', 'Other'));

			if (away === 'offline') {
				await context.setOffline(true);
				room.up = false;
				room.drop();
				await expect(page.getByTestId('disconnected-banner')).toBeVisible();
				seat.held = false;
				await context.setOffline(false);
			} else {
				await setVisibility(page, 'hidden');
				seat.held = room.up = false;
				await page.waitForTimeout(500);
				expect(names).toEqual(['Tester']);
				await setVisibility(page, 'visible');
			}
			await expect.poll(() => names).toEqual(['Tester', 'Tester']);
			await expect(page.getByRole('region', { name: 'Players' })).toBeVisible();
			await expect(page).toHaveURL(/\/play\/ABCD$/);
			await expect(page.getByTestId('disconnected-banner')).toHaveCount(0);
			allowRefusals(browserErrors);
		});
	}

	test('a return that is refused shows the party error', async ({ page, browserErrors }) => {
		const room = await installFakeRoom(page);
		room.phase = 'lobby';
		const seat = { held: true };
		await installParty(page, seat);
		await page.goto(`/party/${PARTY}#name=Tester`);
		await expect(page.getByRole('region', { name: 'Players' })).toBeVisible();
		await page.route('**/api/party/*', (route) =>
			route.fulfill({ status: 400, headers: { 'x-room-code': 'ABCD' }, body: 'Game already started' })
		);
		seat.held = false;
		room.drop();
		await expect(page.getByRole('alert')).toHaveText('Game already started.');
		await expect(page.getByRole('button', { name: 'Watch' })).toBeVisible();
		await expect(page.getByLabel('Your name')).toHaveValue('Tester');
		allowRefusals(browserErrors);
	});

	test('a seat that never holds is retried only once', async ({ page, browserErrors }) => {
		const room = await installFakeRoom(page);
		room.phase = 'lobby';
		const seat = { held: true };
		const names = await installParty(page, seat);
		await page.goto(`/party/${PARTY}#name=Tester`);
		await expect(page.getByRole('region', { name: 'Players' })).toBeVisible();
		seat.held = false;
		room.up = false;
		room.drop();
		await expect(page.getByRole('alert')).toContainText('did not keep your seat');
		await page.waitForTimeout(3000);
		expect(names).toEqual(['Tester', 'Tester']);
		await expect(page.getByRole('button', { name: 'Try again' })).toBeVisible();
		allowRefusals(browserErrors);
	});

	test('/rooms/<code> opens the room page', async ({ page }) => {
		await installFakeRoom(page);
		await page.goto('/rooms/ABCD');
		await expect(page).toHaveURL(/\/play\/ABCD$/);
		await expect(page.getByLabel('Room code')).toHaveValue('ABCD');
	});
});
