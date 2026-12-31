import type { Page } from '@playwright/test';

export const ADA = { id: '6f9619ff-8b86-4d01-b42d-00cf4fc964ff', name: 'Ada', kind: 'full', flag: null } as const;
export const GUEST = { id: '0f0e0d0c-0b0a-4908-8706-050403020100', name: 'Guest 12', kind: 'guest', flag: null } as const;

export interface FakeAccounts {
	/** Who is signed in; null when nobody is, also after a session has expired. */
	account: typeof ADA | typeof GUEST | null;
	/** While false, the accounts service cannot be reached. */
	up: boolean;
	/** Whether the account still holds its seat in the fake room. */
	seated: boolean;
	/** Every accounts path that was requested, in order. */
	paths: string[];
}

/** A game server with accounts on, and the accounts service beside the game at /accounts. */
export async function installFakeAccounts(page: Page): Promise<FakeAccounts> {
	const fake: FakeAccounts = { account: null, up: true, seated: true, paths: [] };
	await page.route('**/api/meta', (route) =>
		// The address is the token issuer; the page must not go there.
		route.fulfill({
			json: { min_players: 2, max_players: 6, difficulties: [], accounts: { public_url: 'https://issuer.invalid', rated_rooms: false } }
		})
	);
	await page.route('**/api/me/rooms', (route) =>
		route.fulfill({ json: fake.seated ? [{ room_code: 'ABCD', phase: 'playing', spectator: false, rated: false }] : [] })
	);
	await page.route(/^[^/]+\/\/[^/]+\/accounts\/v1\//, (route) => {
		const path = new URL(route.request().url()).pathname;
		fake.paths.push(path);
		if (!fake.up) return route.fulfill({ status: 503, contentType: 'text/html', body: 'down' });
		if (path === '/accounts/v1/session/guest') fake.account ??= GUEST;
		if (path === '/accounts/v1/session/logout') fake.account = null;
		if (path.startsWith('/accounts/v1/session/')) {
			const { account } = fake;
			const expires_at = Math.floor(Date.now() / 1000) + 600;
			return route.fulfill({ json: account ? { access_token: `jwt-${account.name}`, expires_at, account } : { account: null } });
		}
		if (path === '/accounts/v1/events') return route.fulfill({ contentType: 'text/event-stream', body: '' });
		return route.fulfill({ json: path === '/accounts/v1/me/games' ? [] : { state: 'idle' } });
	});
	return fake;
}
