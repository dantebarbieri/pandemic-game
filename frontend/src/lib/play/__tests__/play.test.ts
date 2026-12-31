import { afterEach, describe, expect, it, vi } from 'vitest';
import { awaitedSeat, awaitedSeats, canWatchReplay, defaultSeatName, seatName, waitingText } from '../seating';
import {
	DEFAULT_LOCAL_SETUP,
	cleanName,
	clearSession,
	forgetSeat,
	loadLocalSave,
	loadLocalSetup,
	loadSession,
	parseSession,
	rememberSeat,
	rememberedSeat,
	saveLocalSetup,
	saveSession,
	type OnlineSession
} from '../session';
import { backoffMs, parseServerMessage } from '../ws-client';
import { createRoom, joinRoom, myRooms, normalizeRoomCode, wsUrl } from '../rest-client';
import type { PlayerView } from '#lib/play/types.ts';

function memoryStore(initial: Record<string, string> = {}) {
	const data = new Map(Object.entries(initial));
	return {
		getItem: (k: string) => data.get(k) ?? null,
		setItem: (k: string, v: string) => void data.set(k, v),
		removeItem: (k: string) => void data.delete(k)
	};
}

const session: OnlineSession = { code: 'ABCD', token: 't0k', role: 'player', index: 2, name: 'Dee' };

describe('session storage', () => {
	it('round-trips a session and filters by room code', () => {
		const store = memoryStore();
		saveSession(session, store);
		expect(loadSession(undefined, store)).toEqual(session);
		expect(loadSession('ABCD', store)).toEqual(session);
		expect(loadSession('WXYZ', store)).toBeNull();
		clearSession(store);
		expect(loadSession(undefined, store)).toBeNull();
	});

	it('remembers one seat per room on the device until it is forgotten', () => {
		const store = memoryStore();
		const other: OnlineSession = { ...session, code: 'WXYZ', token: 'other', name: 'Eve' };
		rememberSeat(session, store, 1);
		rememberSeat(other, store, 2);
		expect(rememberedSeat(undefined, store)).toEqual(other);
		expect(rememberedSeat('ABCD', store)).toEqual(session);
		rememberSeat({ ...session, index: 3 }, store, 3);
		expect(rememberedSeat(undefined, store)?.index).toBe(3);
		forgetSeat('ABCD', store);
		expect(rememberedSeat('ABCD', store)).toBeNull();
		expect(rememberedSeat(undefined, store)).toEqual(other);
		forgetSeat('WXYZ', store);
		expect(rememberedSeat(undefined, store)).toBeNull();
	});

	it('ignores malformed remembered seats', () => {
		const store = memoryStore({
			'pandemic:remembered-seats': JSON.stringify([{ session: { code: 'ABCD' }, at: 1 }, 'junk', { session, at: 2 }])
		});
		expect(rememberedSeat(undefined, store)).toEqual(session);
		expect(rememberedSeat(undefined, memoryStore({ 'pandemic:remembered-seats': '{oops' }))).toBeNull();
	});

	it('rejects malformed stored values', () => {
		expect(parseSession(null)).toBeNull();
		expect(parseSession('not json')).toBeNull();
		expect(parseSession(JSON.stringify({ code: 'ABCD', token: 1, role: 'player', index: 0 }))).toBeNull();
		expect(parseSession(JSON.stringify({ ...session, role: 'admin' }))).toBeNull();
		expect(parseSession(JSON.stringify({ code: 'ABCD', token: 'x', role: 'spectator', index: 0 }))?.name).toBe('');
	});

	it('cleans display names', () => {
		expect(cleanName('  Ada   Lovelace  ')).toBe('Ada Lovelace');
		expect(cleanName('x'.repeat(40))).toHaveLength(24);
	});

	it('keeps the local setup within the supported player counts', () => {
		const store = memoryStore();
		expect(loadLocalSetup(store)).toEqual(DEFAULT_LOCAL_SETUP);
		saveLocalSetup({ players: 9, difficulty: 'Heroic', names: ['a', 'b'] }, store);
		const loaded = loadLocalSetup(store);
		expect(loaded.players).toBe(DEFAULT_LOCAL_SETUP.players);
		expect(loaded.difficulty).toBe('Heroic');
		saveLocalSetup({ players: 5, difficulty: 'Standard', names: [] }, store);
		expect(loadLocalSetup(store).players).toBe(5);
	});

	it('drops the legacy private-hands setting from stored setups and saves', () => {
		const store = memoryStore({
			'pandemic:local-setup': JSON.stringify({ players: 3, difficulty: 'Heroic', openHands: false, names: [] }),
			'pandemic:local-game': JSON.stringify({ history: '{}', names: ['a'], difficulty: 'Heroic', openHands: false })
		});
		expect(loadLocalSetup(store)).toEqual({ players: 3, difficulty: 'Heroic', names: [], bots: [] });
		expect(loadLocalSave(store)).toEqual({ history: '{}', names: ['a'], difficulty: 'Heroic', bots: [] });
	});
});

describe('seating', () => {
	it('finds whose input the engine needs', () => {
		expect(awaitedSeat({ type: 'Actions', player: 2 })).toBe(2);
		expect(awaitedSeat({ type: 'Respond', player: 1, requester: 0 })).toBe(1);
		expect(awaitedSeat({ type: 'Window', kind: 'BeforeInfect', players: [3, 1] })).toBe(3);
		expect(awaitedSeat({ type: 'Window', kind: 'BeforeInfect', players: [] })).toBeNull();
		expect(awaitedSeat({ type: 'Finished', outcome: 'Won' })).toBeNull();
		expect(awaitedSeats({ type: 'Window', kind: 'BeforeInfect', players: [3, 1] })).toEqual([3, 1]);
		expect(awaitedSeats({ type: 'Forecast', player: 0 })).toEqual([0]);
	});

	it('falls back to numbered names', () => {
		expect(defaultSeatName(0)).toBe('Player 1');
		expect(seatName(['Ann', ' '], 0)).toBe('Ann');
		expect(seatName(['Ann', ' '], 1)).toBe('Player 2');
		expect(seatName([], 4)).toBe('Player 5');
	});

	it('words the waiting state', () => {
		const view = { actions_left: 3, waiting: { type: 'Respond', player: 1, requester: 0 } } as PlayerView;
		expect(waitingText(view, ['Ann', 'Bo'])).toContain('Bo must answer Ann');
		const over = { actions_left: 0, waiting: { type: 'Finished', outcome: 'Won' } } as PlayerView;
		expect(waitingText(over, [])).toBe('The game is won.');
	});
});

describe('accounts on the REST client', () => {
	afterEach(() => vi.unstubAllGlobals());

	function stubFetch(body: unknown) {
		const calls: { url: string; init: RequestInit }[] = [];
		vi.stubGlobal('fetch', async (url: string, init: RequestInit) => {
			calls.push({ url, init });
			return new Response(JSON.stringify(body), { status: 200 });
		});
		return calls;
	}

	it('sends a Bearer token only when signed in', async () => {
		const calls = stubFetch({ room_code: 'ABCD', session_token: 't', player_index: 0 });
		await createRoom({ player_name: 'Ada', rated: true }, 'http://x', 'jwt');
		await joinRoom('ABCD', { player_name: 'Bo' }, 'http://x');
		const headers = calls.map((c) => c.init.headers as Record<string, string>);
		expect(headers[0]).toEqual({ 'content-type': 'application/json', authorization: 'Bearer jwt' });
		expect(headers[1]).toEqual({ 'content-type': 'application/json' });
		expect(JSON.parse(String(calls[0].init.body))).toEqual({ player_name: 'Ada', rated: true });
	});

	it('waits while the server cannot check the account, but not for long', async () => {
		vi.useFakeTimers();
		let busy = 2;
		let after = '2';
		const send = vi.fn(async () =>
			busy-- > 0 ? new Response('wait', { status: 503, headers: { 'retry-after': after } }) : Response.json([])
		);
		vi.stubGlobal('fetch', send);
		const rooms = myRooms('jwt', 'http://x');
		await vi.advanceTimersByTimeAsync(4000);
		expect(await rooms).toEqual([]);
		expect(send).toHaveBeenCalledTimes(3);

		busy = Infinity;
		const failing = expect(myRooms('jwt', 'http://x')).rejects.toMatchObject({ status: 503, message: 'wait' });
		await vi.advanceTimersByTimeAsync(20_000);
		await failing;
		after = '60';
		send.mockClear();
		await expect(myRooms('jwt', 'http://x')).rejects.toMatchObject({ status: 503 });
		expect(send).toHaveBeenCalledOnce();
		vi.useRealTimers();
	});

	it('lists the account rooms', async () => {
		const calls = stubFetch([{ room_code: 'WXYZ', phase: 'playing', spectator: false, rated: true }]);
		const rooms = await myRooms('jwt', 'http://x');
		expect(calls[0].url).toBe('http://x/api/me/rooms');
		expect(calls[0].init.method).toBe('GET');
		expect((calls[0].init.headers as Record<string, string>).authorization).toBe('Bearer jwt');
		expect(rooms[0].room_code).toBe('WXYZ');
	});
});

describe('websocket helpers', () => {
	it('backs off exponentially up to thirty seconds', () => {
		expect([1, 2, 3, 4, 5, 6, 20].map(backoffMs)).toEqual([2000, 4000, 8000, 16000, 30000, 30000, 30000]);
		expect(backoffMs(0)).toBe(2000);
	});

	it('parses typed messages only', () => {
		expect(parseServerMessage('{"type":"Pong"}')).toEqual({ type: 'Pong' });
		expect(parseServerMessage('{"type":"Kicked","reason":"x"}')).toEqual({ type: 'Kicked', reason: 'x' });
		expect(parseServerMessage('"Pong"')).toBeNull();
		expect(parseServerMessage('{"nope":1}')).toBeNull();
		expect(parseServerMessage('{')).toBeNull();
	});

	it('normalizes room codes and builds the socket url', () => {
		expect(normalizeRoomCode(' ab-cd ')).toBe('ABCD');
		expect(wsUrl('https://play.example', 'ABCD', 'a b')).toBe(
			'wss://play.example/api/rooms/ABCD/ws?token=a%20b'
		);
		expect(wsUrl('http://localhost:8080', 'ABCD', 'x')).toBe('ws://localhost:8080/api/rooms/ABCD/ws?token=x');
		expect(wsUrl('https://play.example/pandemic', 'ABCD')).toBe('wss://play.example/pandemic/api/rooms/ABCD/ws');
	});

	it('offers the replay only to players the server would show it to', () => {
		expect(canWatchReplay({ replay_accounts_only: false }, {}, 'player')).toBe(true);
		expect(canWatchReplay({}, {}, 'spectator')).toBe(true);
		const kept = { replay_accounts_only: true };
		expect(canWatchReplay(kept, { account: 'ada' }, 'player')).toBe(true);
		expect(canWatchReplay(kept, { account: 'ada' }, 'spectator')).toBe(false);
		expect(canWatchReplay(kept, {}, 'player')).toBe(false);
	});
});
