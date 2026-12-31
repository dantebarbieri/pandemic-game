import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { ADA, installFakeAccounts } from './fake-accounts';
import { installFakeRoom } from './fake-room';

// Playing by name while the server has accounts, and seats that belong to an account. The room
// server and the accounts service are faked.

const REMEMBERED = 'pandemic:remembered-seats';
const PARTY = '3f2b8c1e-7a4d-4e0b-9c55-0d1f6a2b7e90';

const board = (page: Page) => page.getByRole('group', { name: /World map/i });
const remembered = (page: Page) => page.evaluate((key) => localStorage.getItem(key), REMEMBERED);

/** Leaves a seat of Ada's in this browser, as if she had signed out since. */
async function keepSeat(page: Page, party?: string): Promise<void> {
	const session = { code: 'ABCD', token: '', account: ADA.id, role: 'player', index: 0, name: 'Tester', party };
	await page.goto('./rules');
	await page.evaluate(([key, value]) => localStorage.setItem(key, value), [REMEMBERED, JSON.stringify([{ session, at: 1 }])]);
}

test.describe('with accounts', () => {
	const widget = (page: Page) => page.locator('header.nav accounts-header');

	test('opening the game never makes an account', async ({ page }) => {
		const accounts = await installFakeAccounts(page);
		for (const path of ['./', './play', './play?mode=local', './replay', './rules']) {
			await page.goto(path);
			await expect(widget(page).getByRole('link', { name: 'Sign in' })).toBeVisible();
		}
		await expect(widget(page).getByRole('button', { name: 'Continue as guest' })).toBeVisible();
		expect(new Set(accounts.paths)).toEqual(new Set(['/accounts/v1/session/ensure']));
	});

	test('signing in leads to the accounts pages and back here', async ({ page }) => {
		await installFakeAccounts(page);
		await page.goto('./play?mode=local');
		const link = widget(page).getByRole('link', { name: 'Sign in' });
		await expect(link).toHaveAttribute('href', /\/accounts\/login\?/);
		const url = new URL((await link.getAttribute('href'))!);
		expect(url.origin).toBe(new URL(page.url()).origin);
		expect(url.searchParams.get('return_to')).toBe('/pandemic/play?mode=local');
	});

	test('a guest account is made only by its button, and signing out goes back to names', async ({ page }) => {
		const accounts = await installFakeAccounts(page);
		await installFakeRoom(page);
		await page.goto('./play');
		await widget(page).getByRole('button', { name: 'Continue as guest' }).click();
		await expect(widget(page).getByRole('link', { name: 'Save account' })).toBeVisible();
		await expect(page.getByTestId('signed-out')).toHaveCount(0);
		await widget(page).getByRole('button', { name: 'Sign out' }).click();
		await expect(page.getByTestId('signed-out')).toBeVisible();
		expect(accounts.paths.filter((path) => /guest|logout/.test(path))).toEqual(['/accounts/v1/session/guest', '/accounts/v1/session/logout']);
		const request = page.waitForRequest('**/api/rooms');
		await page.getByLabel('Your name').fill('Tester');
		await page.getByRole('button', { name: /create a room/i }).click();
		expect((await request).headers().authorization).toBeUndefined();
	});

	test('an expired session goes back to names', async ({ page }) => {
		const accounts = await installFakeAccounts(page);
		accounts.account = ADA;
		await page.goto('./play');
		await expect(widget(page).getByText('Saved account')).toBeVisible();
		accounts.account = null;
		await page.evaluate(() => window.dispatchEvent(new Event('focus')));
		await expect(page.getByTestId('signed-out')).toBeVisible();
	});

	test('people play by name while accounts cannot be reached', async ({ page, browserErrors }) => {
		const accounts = await installFakeAccounts(page);
		accounts.up = false;
		await installFakeRoom(page);
		await page.goto('./play');
		await expect(widget(page).getByRole('button', { name: 'Try again' })).toBeVisible();
		await page.getByLabel('Your name').fill('Tester');
		await page.getByRole('button', { name: /create a room/i }).click();
		await board(page).waitFor();
		accounts.up = true;
		await page.goto('./play?mode=local');
		await expect(widget(page).getByRole('link', { name: 'Sign in' })).toBeVisible();
		accounts.up = false;
		await page.goto('./rules');
		await expect(widget(page).getByRole('button', { name: 'Try again' })).toBeVisible();
		accounts.up = true;
		await widget(page).getByRole('button', { name: 'Try again' }).click();
		await expect(widget(page).getByRole('link', { name: 'Sign in' })).toBeVisible();
		// The browser reports each refused request itself.
		browserErrors.splice(0, browserErrors.length, ...browserErrors.filter((error) => !error.includes('503')));
	});
	test('a signed-out visitor creates a room with just a name', async ({ page }) => {
		await installFakeAccounts(page);
		const room = await installFakeRoom(page);
		const sent: (string | undefined)[] = [];
		page.on('request', (r) => r.url().endsWith('/api/rooms') && sent.push(r.headers().authorization));
		await page.goto('./play');
		await expect(page.getByTestId('signed-out')).toHaveCount(0);
		await page.getByLabel('Your name').fill('Tester');
		await page.getByRole('button', { name: /create a room/i }).click();
		await board(page).waitFor();
		expect(sent).toEqual([undefined]);
		expect(room.hellos).toEqual([]);
	});

	test('an account takes its seat with a token and opens it by signing in', async ({ page }) => {
		const accounts = await installFakeAccounts(page);
		accounts.account = ADA;
		const room = await installFakeRoom(page);
		await page.goto('./play');
		// Ada is known once her name is filled in.
		await expect(page.getByLabel('Your name')).toHaveValue('Ada');
		const request = page.waitForRequest('**/api/rooms');
		await page.getByRole('button', { name: /create a room/i }).click();
		expect((await request).headers().authorization).toBe('Bearer jwt-Ada');
		await board(page).waitFor();
		expect(room.hellos).toEqual(['jwt-Ada']);
		expect(await remembered(page)).toContain(ADA.id);
		// The server knows her by the name of her seat.
		expect(await remembered(page)).toContain('"name":"Tester"');
		await page.reload();
		await board(page).waitFor();
		expect(room.hellos).toEqual(['jwt-Ada', 'jwt-Ada']);
	});

	test("an account's seat is kept while signed out, and asks for a sign-in", async ({ page }) => {
		await installFakeAccounts(page);
		const room = await installFakeRoom(page);
		await keepSeat(page);
		await page.goto('./play/ABCD');
		await page.getByRole('button', { name: 'Rejoin as Tester' }).click();
		const ask = page.getByTestId('seat-sign-in');
		await expect(ask).toBeVisible();
		await expect(ask.getByRole('link', { name: 'Sign in' })).toBeVisible();
		await ask.getByRole('button', { name: 'Back to play' }).click();
		await expect(page.getByTestId('remembered-seat')).toBeVisible();
		expect(await remembered(page)).toContain(ADA.id);
		expect(room.connections).toBe(0);
	});

	test.describe('a turn alert opens /rooms/<code>', () => {
		const ask = (page: Page) => page.getByTestId('room-link');

		/** Leaves a seat in the room that was taken with just a name. */
		async function keepAnonymousSeat(page: Page) {
			await page.goto('./rules');
			const session = { code: 'ABCD', token: 'tok', role: 'player', index: 0, name: 'Nemo' };
			await page.evaluate(([key, value]) => localStorage.setItem(key, value), [REMEMBERED, JSON.stringify([{ session, at: 1 }])]);
		}

		test('and a signed-in player is back in the seat, also on a new device', async ({ page }) => {
			const accounts = await installFakeAccounts(page);
			accounts.account = ADA;
			const room = await installFakeRoom(page);
			await page.goto('./rooms/abcd');
			await board(page).waitFor();
			expect(new URL(page.url()).pathname).toBe('/pandemic/play/ABCD');
			expect(room.hellos).toEqual(['jwt-Ada']);
		});

		test('and signing in leads back to the seat', async ({ page }) => {
			const accounts = await installFakeAccounts(page);
			const room = await installFakeRoom(page);
			await page.route('**/accounts/login?*', (route) => {
				accounts.account = ADA;
				return route.fulfill({ status: 302, headers: { location: new URL(route.request().url()).searchParams.get('return_to')! } });
			});
			await page.goto('./rooms/ABCD');
			await ask(page).getByRole('link', { name: 'Sign in' }).click();
			await board(page).waitFor();
			expect(room.hellos).toEqual(['jwt-Ada']);
		});

		test('and a seat taken with just a name is given up only when asked', async ({ page }) => {
			const accounts = await installFakeAccounts(page);
			accounts.account = ADA;
			const room = await installFakeRoom(page);
			await keepAnonymousSeat(page);
			await page.goto('./rooms/ABCD');
			await expect(ask(page).getByRole('button', { name: "Use my account's seat" })).toBeVisible();
			expect(room.connections).toBe(0);
			expect(await remembered(page)).toContain('"token":"tok"');
			await ask(page).getByRole('button', { name: 'Continue as Nemo' }).click();
			await board(page).waitFor();
			expect(room.hellos).toEqual([]);
			expect(await remembered(page)).toContain('"token":"tok"');

			// The same tab now plays that seat, and is still asked.
			await page.goto('./rooms/ABCD');
			await ask(page).getByRole('button', { name: "Use my account's seat" }).click();
			await board(page).waitFor();
			expect(room.hellos).toEqual(['jwt-Ada']);
			expect(await remembered(page)).toContain(ADA.id);
		});

		test('and an account without a seat gets the room page', async ({ page }) => {
			const accounts = await installFakeAccounts(page);
			accounts.account = ADA;
			accounts.seated = false;
			const room = await installFakeRoom(page);
			await page.goto('./rooms/ABCD');
			await expect(page.getByLabel('Room code')).toHaveValue('ABCD');
			expect(room.connections).toBe(0);
		});

		test('and the seat opens by itself after an outage', async ({ page, browserErrors }) => {
			const accounts = await installFakeAccounts(page);
			accounts.account = ADA;
			accounts.up = false;
			await installFakeRoom(page);
			await page.goto('./rooms/ABCD');
			await expect(ask(page).getByRole('alert')).toBeVisible();
			await expect(ask(page).getByRole('button', { name: 'Try again' })).toBeVisible();
			accounts.up = true;
			await board(page).waitFor();
			browserErrors.splice(0, browserErrors.length, ...browserErrors.filter((error) => !error.includes('503')));
		});
	});

	test('a party link keeps the seat of an account, or joins by name instead', async ({ page }) => {
		await installFakeAccounts(page);
		await installFakeRoom(page);
		const names: string[] = [];
		await page.route('**/api/party/*', (route) => {
			names.push(route.request().postDataJSON().player_name);
			return route.fulfill({ json: { room_code: 'ABCD', session_token: 'tok', player_index: 0, created: false } });
		});
		await keepSeat(page, PARTY);
		await page.goto(`./party/${PARTY}#name=Tester`);
		await expect(page.getByRole('alert')).toContainText('Sign in to get back to it.');
		await expect(page.locator('main').getByRole('link', { name: 'Sign in' })).toBeVisible();
		expect(names).toEqual([]);
		expect(await remembered(page)).toContain(ADA.id);
		await page.getByRole('button', { name: 'Join with this name instead' }).click();
		await board(page).waitFor();
		expect(names).toEqual(['Tester']);
	});

	test('a finished game offers its replay only to those who may see it', async ({ page }) => {
		const accounts = await installFakeAccounts(page);
		const room = await installFakeRoom(page);
		room.phase = 'finished';
		const replay = page.getByRole('link', { name: 'Watch the replay' });
		const finished = page.getByRole('region', { name: 'Game result' }).getByRole('button', { name: 'Play again' });
		await page.goto('./play');
		await page.getByLabel('Your name').fill('Tester');
		await page.getByRole('button', { name: /create a room/i }).click();
		await expect(finished).toBeVisible();
		await expect(replay).toHaveAttribute('href', '/pandemic/replay?ref=r1');

		room.replayAccountsOnly = true;
		await page.reload();
		await expect(finished).toBeVisible();
		await expect(replay).toHaveCount(0);

		accounts.account = ADA;
		await page.evaluate(() => sessionStorage.clear());
		await keepSeat(page);
		await page.goto('./play/ABCD');
		await page.getByRole('button', { name: 'Rejoin as Tester' }).click();
		await expect(replay).toBeVisible();
	});
});
