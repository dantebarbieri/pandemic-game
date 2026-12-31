import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { BrowserContext, Page, WebSocketRoute } from '@playwright/test';
import * as glue from '../src/lib/pkg/pandemic_wasm.js';

// A fake room server for the online specs: REST answers from `route`, the room socket from
// `routeWebSocket` (on a page, or on a whole context so several tabs share one room). Views are
// real ones, produced by the same WASM engine. Like the real server, a new socket for the seat
// replaces the live one, which is sent `Replaced` and closed.

const CODE = 'ABCD';

interface RawGame {
	view(viewer: number): string;
	start_events(): string;
	apply(actor: number, action_json: string): string;
	revision(): number;
}

let ready = false;
function engine(seed: number): RawGame {
	if (!ready) {
		const bytes = readFileSync(fileURLToPath(new URL('../src/lib/pkg/pandemic_wasm_bg.wasm', import.meta.url)));
		(glue as unknown as { initSync(o: { module: Uint8Array }): void }).initSync({ module: bytes });
		ready = true;
	}
	const Game = (glue as unknown as { WasmGame: new (c: string) => RawGame }).WasmGame;
	return new Game(JSON.stringify({ players: 2, difficulty: 'Introductory', seed: String(seed) }));
}

export interface FakeRoom {
	/** While false, every socket attempt is closed at once, like an unreachable server. */
	up: boolean;
	/** The room no longer exists (server restart or expiry): REST answers 404, sockets close. */
	gone: boolean;
	/** Whether a new socket is told that a bot plays the other seat while its player is away. */
	standIn: boolean;
	/** What a new socket is told; a lobby gets no game. */
	phase: 'lobby' | 'playing' | 'finished';
	/** An account had a seat in the finished game, so only accounts may see its replay. */
	replayAccountsOnly: boolean;
	/** Game tokens that opened a socket for an account's seat. */
	hellos: string[];
	/** Frames the page sent, in order (Ping frames excluded). */
	received: { type: string; rev?: number; action?: { type: string } }[];
	/** Sockets opened so far. */
	connections: number;
	/** Close the live socket, as a dropped connection would. */
	drop(): void;
	/** Apply an action as the other seat (a teammate), pushing the result to the page. */
	teammate(action: unknown): void;
	/** Revision the room is at (what the next accepted action must carry). */
	rev(): number;
	/** Pretend the board moved on without the page knowing: the next page action will be stale. */
	bumpSilently(): void;
}

export async function installFakeRoom(page: Page | BrowserContext, seed = 777): Promise<FakeRoom> {
	const game = engine(seed);
	const probe = JSON.parse(game.view(0)) as { turn: number };
	const seat = probe.turn;
	const events = JSON.parse(game.start_events());
	let rev = 1;

	const room: FakeRoom = {
		up: true,
		gone: false,
		standIn: false,
		phase: 'playing',
		replayAccountsOnly: false,
		hellos: [],
		received: [],
		connections: 0,
		drop: () => live?.close(),
		teammate: (action) => {
			const other = 1 - seat;
			const reply = JSON.parse(game.apply(other, JSON.stringify(action)));
			if (reply.ok) {
				rev++;
				live?.send(
					JSON.stringify({
						type: 'ActionApplied',
						rev,
						player: other,
						action,
						events: reply.events,
						state: JSON.parse(game.view(seat))
					})
				);
			}
		},
		rev: () => rev,
		bumpSilently: () => {
			rev++;
		}
	};
	let live: WebSocketRoute | null = null;

	await page.route('**/api/rooms', (route) =>
		route.request().method() === 'POST'
			? route.fulfill({ json: { room_code: CODE, player_index: 0, ...(!route.request().headers().authorization && { session_token: 'tok' }) } })
			: route.fallback()
	);
	await page.route(`**/api/rooms/${CODE}`, (route) =>
		room.gone
			? route.fulfill({ status: 404, json: { error: 'NotFound', message: 'Room not found' } })
			: route.fulfill({ json: { room_code: CODE, players_joined: 2, max_players: 5, difficulty: 'Introductory', phase: 'playing' } })
	);
	await page.routeWebSocket(new RegExp(`/api/rooms/${CODE}/ws`), (ws) => {
		if (!room.up || room.gone) {
			ws.close();
			return;
		}
		room.connections++;
		if (live) {
			live.send(JSON.stringify({ type: 'Replaced' }));
			void live.close();
		}
		live = ws;
		ws.onMessage((raw) => {
			const msg = JSON.parse(String(raw)) as { type: string; token?: string; rev?: number; action?: { type: string } };
			if (msg.type === 'Ping') return;
			if (msg.type === 'Hello') {
				room.hellos.push(msg.token ?? '');
				ws.send(JSON.stringify({ type: 'Welcome', player_index: 0 }));
				return welcome();
			}
			room.received.push(msg);
			if (msg.type !== 'Action') return;
			if (msg.rev !== rev) {
				ws.send(JSON.stringify({ type: 'Error', code: 'StaleState', message: 'stale' }));
				ws.send(JSON.stringify({ type: 'GameState', rev, state: JSON.parse(game.view(seat)) }));
				return;
			}
			const reply = JSON.parse(game.apply(seat, JSON.stringify(msg.action)));
			if (!reply.ok) {
				ws.send(JSON.stringify({ type: 'Error', code: 'BadRequest', message: reply.error.message ?? 'rejected' }));
				return;
			}
			rev++;
			ws.send(
				JSON.stringify({
					type: 'ActionApplied',
					rev,
					player: seat,
					action: msg.action,
					events: reply.events,
					state: JSON.parse(game.view(seat))
				})
			);
		});
		ws.onClose(() => {
			if (live === ws) live = null;
		});
		const players = [
			{ slot: 0, player_id: seat, name: 'Tester', connected: true, disconnect_secs: null },
			{ slot: 1, player_id: 1 - seat, name: 'Friend', connected: !room.standIn, disconnect_secs: null, ...(room.standIn && { bot: 'planner', bot_takeover: true }) }
		];
		const welcome = () => {
			ws.send(
				JSON.stringify({
					type: 'RoomState',
					state: {
						room_code: CODE,
						phase: room.phase,
						players,
						spectators: [],
						min_players: 2,
						max_players: 5,
						difficulty: 'Introductory',
						open_hands: true,
						creator: 0,
						idle_timeout_secs: null,
						last_outcome: room.phase === 'finished' ? 'Won' : null,
						replay_ref: room.phase === 'finished' ? 'r1' : null,
						replay_accounts_only: room.replayAccountsOnly
					}
				})
			);
			if (room.phase === 'playing') ws.send(JSON.stringify({ type: 'GameStarted', rev, events, state: JSON.parse(game.view(seat)) }));
			if (room.phase === 'finished') {
				const state = { ...JSON.parse(game.view(seat)), outcome: 'Won', waiting: { type: 'Finished', outcome: 'Won' }, legal: [] };
				ws.send(JSON.stringify({ type: 'GameState', rev, state }));
			}
		};
		// Without a token the socket starts with `Hello`.
		if (new URL(ws.url()).searchParams.has('token')) welcome();
	});
	return room;
}

/** Create the room through the real entry screen and wait for the board. */
export async function enterFakeRoom(page: Page): Promise<void> {
	await page.goto('./play');
	await page.getByLabel('Your name').fill('Tester');
	await page.getByRole('button', { name: /create a room/i }).click();
	await page.getByRole('group', { name: /World map/i }).waitFor();
}
