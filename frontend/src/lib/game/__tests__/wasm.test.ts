import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import { LocalEngine, loadMap, loadWasmFromBytes, type WasmApi } from '#lib/wasm.ts';
import { layoutMap } from '../map';
import { groupLegal } from '../actions';
import { describeEvent } from '../log';
import type { GameConfig, MapCity, PlayerAction, PlayerView } from '#lib/play/types.ts';

let wasm: WasmApi;
let cities: MapCity[];

beforeAll(async () => {
	const path = fileURLToPath(new URL('../../pkg/pandemic_wasm_bg.wasm', import.meta.url));
	wasm = await loadWasmFromBytes(readFileSync(path));
	cities = loadMap(wasm);
});

const config = (over: Partial<GameConfig> = {}): GameConfig => ({
	players: 2,
	difficulty: 'Introductory',
	seed: '20240607',
	...over
});

/** The seat whose input the engine is waiting for, or null when the game is over. */
function awaited(view: PlayerView): number | null {
	const w = view.waiting;
	if (w.type === 'Finished') return null;
	if (w.type === 'Window') return w.players[0] ?? null;
	return w.player;
}

/** A simple bot: always take the first sensible legal action for the awaited seat. */
function pick(view: PlayerView): PlayerAction {
	const g = groupLegal(view.legal);
	if (g.discards.length > 0) return g.discards[0];
	if (g.forecastOrder) return g.forecastOrder;
	if (g.canPassWindow) return { type: 'PassWindow' };
	if (g.canApprove) return { type: 'Approve' };
	const drive = g.moves.find((m) => m.mv.type === 'Drive' && m.target === view.turn);
	if (drive && view.actions_left > 0) return drive;
	return { type: 'EndActions' };
}

describe('real wasm: map table', () => {
	it('exposes 48 consistent cities', () => {
		expect(cities).toHaveLength(48);
		cities.forEach((c, i) => {
			expect(c.id).toBe(i);
			expect(c.adjacent.length).toBeGreaterThan(0);
			for (const n of c.adjacent) expect(cities[n].adjacent).toContain(i);
		});
	});

	it('lays out three wrap-around edges and keeps cities on the canvas', () => {
		const layout = layoutMap(cities);
		const wraps = layout.edges.filter((e) => e.wrap).map((e) => [cities[e.a].name, cities[e.b].name].sort());
		expect(wraps).toHaveLength(3);
		expect(wraps).toContainEqual(['Los Angeles', 'Sydney']);
		for (const p of layout.points) {
			expect(p.x).toBeGreaterThan(0);
			expect(p.x).toBeLessThan(layout.width);
			expect(p.y).toBeGreaterThan(0);
			expect(p.y).toBeLessThan(layout.height);
		}
	});
});

describe('real wasm: local game', () => {
	it('deals a two-player game with the expected view shape', () => {
		const game = LocalEngine.create(wasm, config());
		const view = game.view(0);
		expect(view.viewer).toBe(0);
		expect(view.players).toHaveLength(2);
		expect(view.cities).toHaveLength(48);
		expect(view.players[0].hand_size).toBe(4);
		expect(view.players[0].hand).toHaveLength(4);
		expect(view.epidemics_total).toBe(4);
		expect(view.outbreaks).toBe(0);
		expect(view.cities.filter((c) => c.station)).toHaveLength(1);
		const cubes = view.cities.reduce((n, c) => n + c.cubes.reduce((a, b) => a + b, 0), 0);
		expect(cubes).toBe(18);
		expect(view.waiting).toEqual({ type: 'Actions', player: view.turn });
		expect(view.actions_left).toBe(4);
		expect(groupLegal(game.view(view.turn).legal).canEnd).toBe(true);
		expect(game.startEvents().some((e) => e.type === 'GameStarted')).toBe(true);
		game.dispose();
	});

	it('deals roles from the role-choice marks in a local config', () => {
		const game = LocalEngine.create(wasm, config({ players: 3, role_preferences: [['Medic'], ['Medic', 'Scientist'], []] }));
		const players = game.view(null).players;
		expect(players.map((p) => p.role).slice(0, 2)).toEqual(['Medic', 'Scientist']);
		expect(players[2].role_preferences).toEqual([]);
		game.dispose();
	});

	it('shows every hand to every seat and spectator, even for a legacy private config', () => {
		const legacy = { ...config(), open_hands: false } as GameConfig;
		const game = LocalEngine.create(wasm, legacy);
		const seat0 = game.view(0);
		expect(seat0.players[1].hand).toHaveLength(4);
		const spectator = game.view(null);
		expect(spectator.viewer).toBeNull();
		expect(spectator.players.map((p) => p.hand)).toEqual(seat0.players.map((p) => p.hand));
		expect(spectator.legal).toEqual([]);
		expect(spectator.forecast).toBeNull();
		for (const key of ['seed', 'open_hands', 'player_deck', 'infection_deck']) {
			expect(spectator).not.toHaveProperty(key);
		}
	});

	it('plays several turns and reports readable events', () => {
		const game = LocalEngine.create(wasm, config());
		const ctx = {
			city: (id: number) => cities[id].name,
			seat: (s: number) => `Player ${s + 1}`
		};
		let turnsSeen = new Set<number>();
		for (let step = 0; step < 300; step++) {
			let view = game.view(null);
			const seat = awaited(view);
			if (seat === null) break;
			view = game.view(seat);
			turnsSeen.add(view.turn_number);
			const reply = game.apply(seat, pick(view));
			expect(reply.ok).toBe(true);
			if (reply.ok) {
				for (const ev of reply.events) expect(describeEvent(ev, ctx).text.length).toBeGreaterThan(3);
			}
			if (turnsSeen.size >= 4) break;
		}
		expect(turnsSeen.size).toBeGreaterThanOrEqual(4);
		const after = game.view(0);
		expect(after.turn_number).toBeGreaterThanOrEqual(4);
		expect(after.player_deck_size).toBeLessThan(48 + 5 - 8);
		game.dispose();
	});

	it('rejects illegal actions with a rule error', () => {
		const game = LocalEngine.create(wasm, config());
		const view = game.view(0);
		const other = (view.turn + 1) % 2;
		const reply = game.apply(other, { type: 'EndActions' });
		expect(reply.ok).toBe(false);
		if (!reply.ok) {
			expect(typeof reply.error.kind).toBe('string');
			expect(reply.error.message.length).toBeGreaterThan(0);
		}
		expect(game.view(0).actions_left).toBe(4);
	});

	it('replays a saved history into an identical game', () => {
		const game = LocalEngine.create(wasm, config({ players: 3, seed: '99' }));
		for (let i = 0; i < 12; i++) {
			const seat = awaited(game.view(null));
			if (seat === null) break;
			const reply = game.apply(seat, pick(game.view(seat)));
			expect(reply.ok).toBe(true);
		}
		const copy = LocalEngine.fromHistory(wasm, game.history());
		for (const viewer of [null, 0, 1, 2]) {
			expect(copy.view(viewer)).toEqual(game.view(viewer));
		}
	});
});
