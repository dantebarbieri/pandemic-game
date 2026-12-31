import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { heldPartySeat, joinParty, nameFromHash, partyErrorText, watchableRoom, watchParty } from '../party';
import { ApiError } from '../rest-client';
import { loadSession, partySeats, rememberSeat, rememberedSeat, saveSession, SignInNeeded, type OnlineSession } from '../session';

const PARTY = '6f9619ff-8b86-4d01-b42d-00cf4fc964ff';
const seat: OnlineSession = { code: 'BCDF', token: 't0k', role: 'player', index: 1, name: 'Mom', party: PARTY };

function memoryStore() {
	const data = new Map<string, string>();
	return {
		getItem: (k: string) => data.get(k) ?? null,
		setItem: (k: string, v: string) => void data.set(k, v),
		removeItem: (k: string) => void data.delete(k)
	};
}

const holds = vi.fn<(code: string, account: string) => Promise<boolean | null>>();
let calls: { url: string; init?: RequestInit }[];
function answer(...responses: Response[]) {
	vi.stubGlobal('fetch', async (url: string, init?: RequestInit) => {
		calls.push({ url, init });
		const res = responses.shift();
		if (!res) throw new TypeError('offline');
		return res;
	});
}

beforeEach(() => {
	calls = [];
	holds.mockReset();
	vi.stubGlobal('sessionStorage', memoryStore());
	vi.stubGlobal('localStorage', memoryStore());
});
afterEach(() => vi.unstubAllGlobals());

describe('party links', () => {
	it('reads a cleaned name from the link', () => {
		expect(nameFromHash('#name=Mom')).toBe('Mom');
		expect(nameFromHash('#name=%20Jos%C3%A9%20%20B%20')).toBe('José B');
		expect(nameFromHash(`#name=${'x'.repeat(40)}`)).toHaveLength(24);
		expect(nameFromHash('#name=%')).toBe('%');
		expect(nameFromHash('')).toBe('');
	});

	it('finds the seats of this party only, the tab first', () => {
		rememberSeat({ ...seat, code: 'GHJK' }, undefined, 1);
		rememberSeat({ ...seat, code: 'MNPQ', party: 'other' }, undefined, 2);
		rememberSeat({ ...seat, code: 'RSTV', party: undefined }, undefined, 3);
		saveSession(seat);
		expect(partySeats(PARTY).map((s) => s.code)).toEqual(['BCDF', 'GHJK']);
	});

	it('returns to a held seat instead of joining again', async () => {
		rememberSeat(seat);
		answer(new Response('', { status: 400 }));
		expect(await heldPartySeat(PARTY, holds)).toEqual(seat);
		expect(calls[0].url).toMatch(/^http.*\/api\/rooms\/BCDF\/ws\?token=t0k$/);
	});

	it('forgets a seat the server released, but not when it cannot ask', async () => {
		saveSession(seat);
		rememberSeat(seat);
		answer();
		await expect(heldPartySeat(PARTY, holds)).rejects.toThrow('Could not reach');
		answer(new Response('', { status: 502 }));
		await expect(heldPartySeat(PARTY, holds)).rejects.toThrow();
		expect(rememberedSeat('BCDF')).toEqual(seat);

		answer(new Response('', { status: 401 }), new Response('', { status: 401 }));
		expect(await heldPartySeat(PARTY, holds)).toBeNull();
		expect(rememberedSeat('BCDF')).toBeNull();
		expect(loadSession()).toBeNull();
	});

	it('asks accounts about a seat an account holds, and keeps one it passes over', async () => {
		const kept: OnlineSession = { ...seat, token: '', account: 'ada' };
		rememberSeat(kept);
		answer();
		holds.mockResolvedValueOnce(true);
		expect(await heldPartySeat(PARTY, holds)).toEqual(kept);
		expect(holds).toHaveBeenCalledWith('BCDF', 'ada');

		holds.mockRejectedValueOnce(new SignInNeeded());
		await expect(heldPartySeat(PARTY, holds)).rejects.toThrow('Sign in');
		holds.mockResolvedValueOnce(null);
		expect(await heldPartySeat(PARTY, holds)).toBeNull();
		expect(rememberedSeat('BCDF')).toEqual(kept);

		holds.mockResolvedValueOnce(false);
		expect(await heldPartySeat(PARTY, holds)).toBeNull();
		expect(rememberedSeat('BCDF')).toBeNull();
		expect(calls).toEqual([]);
	});

	it('remembers the account, not a token, for an account\'s seat', async () => {
		answer(Response.json({ room_code: 'BCDF', player_index: 1, created: false }));
		expect(await joinParty(PARTY, 'Mom', 'jwt', 'ada')).toEqual({ ...seat, token: '', account: 'ada', unconfirmed: true });
	});

	it('joins and watches as the normal flow does', async () => {
		answer(
			Response.json({ room_code: 'BCDF', session_token: 't0k', player_index: 1, created: false }),
			Response.json({ session_token: 'w', spectator_index: 0 })
		);
		expect(await joinParty(PARTY, 'Mom', 'jwt')).toEqual({ ...seat, unconfirmed: true });
		expect(calls[0].url).toMatch(new RegExp(`/api/party/${PARTY}$`));
		expect(calls[0].init?.body).toBe('{"player_name":"Mom"}');
		expect((calls[0].init?.headers as Record<string, string>).authorization).toBe('Bearer jwt');
		expect(await watchParty(PARTY, 'BCDF', 'Mom')).toEqual({ ...seat, token: 'w', role: 'spectator', index: 0, unconfirmed: true });
	});

	it('offers watching only when the room has no seat to give', async () => {
		answer(new Response('Game already started', { status: 400, headers: { 'x-room-code': 'BCDF' } }));
		const refused = await joinParty(PARTY, 'Mom').catch((e: unknown) => e);
		expect(partyErrorText(refused)).toBe('Game already started.');
		answer(Response.json({ phase: 'playing', players_joined: 2, max_players: 6 }));
		expect(await watchableRoom(refused)).toBe('BCDF');
		answer(Response.json({ phase: 'lobby', players_joined: 6, max_players: 6 }));
		expect(await watchableRoom(refused)).toBe('BCDF');
		answer(Response.json({ phase: 'lobby', players_joined: 2, max_players: 6 }));
		expect(await watchableRoom(refused)).toBeNull();
		expect(await watchableRoom(new ApiError(400, 'Name cannot be empty'))).toBeNull();
	});

	it('hides proxy error pages', () => {
		expect(partyErrorText(new ApiError(502, '<html>'))).not.toContain('<');
	});
});
