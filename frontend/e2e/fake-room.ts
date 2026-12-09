import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { Page, WebSocketRoute } from '@playwright/test';
import * as glue from '../src/lib/pkg/pandemic_wasm.js';

// A fake room server for the online-disconnect specs: REST answers from `page.route`, the room
// socket from `page.routeWebSocket`. Views are real ones, produced by the same WASM engine.

const CODE = 'ABCD';

interface RawGame {
	view(viewer: number): string;
	start_events(viewer: number): string;
	apply(actor: number, action_json: string, viewer: number): string;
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
	return new Game(JSON.stringify({ players: 2, difficulty: 'Introductory', seed: String(seed), open_hands: true }));
}

export interface FakeRoom {
	/** While false, every socket attempt is closed at once, like an unreachable server. */
	up: boolean;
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

export async function installFakeRoom(page: Page, seed = 777): Promise<FakeRoom> {
	const game = engine(seed);
	const probe = JSON.parse(game.view(0)) as { turn: number };
	const seat = probe.turn;
	const events = JSON.parse(game.start_events(seat));
	let rev = 1;

	const room: FakeRoom = {
		up: true,
		received: [],
		connections: 0,
		drop: () => live?.close(),
		teammate: (action) => {
			const other = 1 - seat;
			const reply = JSON.parse(game.apply(other, JSON.stringify(action), seat));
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
			? route.fulfill({ json: { room_code: CODE, session_token: 'tok', player_index: 0 } })
			: route.fallback()
	);
	await page.route(`**/api/rooms/${CODE}`, (route) =>
		route.fulfill({ json: { room_code: CODE, players_joined: 2, max_players: 5, difficulty: 'Introductory', phase: 'playing' } })
	);
	await page.routeWebSocket(new RegExp(`/api/rooms/${CODE}/ws`), (ws) => {
		if (!room.up) {
			ws.close();
			return;
		}
		room.connections++;
		live = ws;
		ws.onMessage((raw) => {
			const msg = JSON.parse(String(raw)) as { type: string; rev?: number; action?: { type: string } };
			if (msg.type === 'Ping') return;
			room.received.push(msg);
			if (msg.type !== 'Action') return;
			if (msg.rev !== rev) {
				ws.send(JSON.stringify({ type: 'Error', code: 'StaleState', message: 'stale' }));
				ws.send(JSON.stringify({ type: 'GameState', rev, state: JSON.parse(game.view(seat)) }));
				return;
			}
			const reply = JSON.parse(game.apply(seat, JSON.stringify(msg.action), seat));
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
			{ slot: 1, player_id: 1 - seat, name: 'Friend', connected: true, disconnect_secs: null }
		];
		ws.send(
			JSON.stringify({
				type: 'RoomState',
				state: {
					room_code: CODE,
					phase: 'playing',
					players,
					spectators: [],
					min_players: 2,
					max_players: 5,
					difficulty: 'Introductory',
					open_hands: true,
					creator: 0,
					idle_timeout_secs: null,
					last_outcome: null
				}
			})
		);
		ws.send(JSON.stringify({ type: 'GameStarted', rev, events, state: JSON.parse(game.view(seat)) }));
	});
	return room;
}

/** Create the room through the real entry screen and wait for the board. */
export async function enterFakeRoom(page: Page): Promise<void> {
	await page.goto('/play');
	await page.getByLabel('Your name').fill('Tester');
	await page.getByRole('button', { name: /create a room/i }).click();
	await page.getByRole('group', { name: /World map/i }).waitFor();
}
