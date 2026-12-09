import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import { loadMap, loadWasmFromBytes, type WasmApi } from '#lib/wasm.ts';
import type { GameEvent, MapCity } from '#lib/play/types.ts';
import {
	EVENT_SCENES,
	SCENE_NAMES,
	buildScene,
	cubesOnMap,
	hasEventCard,
	isSceneName,
	sceneBatch,
	stationCount,
	type GameScene,
	type SceneName
} from '../scenes';
import { validateEvents, validateView } from '../validate';
import { LAB_LOBBY, LAB_LOBBY_SESSION } from '../fixtures';

let wasm: WasmApi;
let map: MapCity[];

beforeAll(async () => {
	const path = fileURLToPath(new URL('../../pkg/pandemic_wasm_bg.wasm', import.meta.url));
	wasm = await loadWasmFromBytes(readFileSync(path));
	map = loadMap(wasm);
});

function game(name: SceneName): GameScene {
	const scene = buildScene(name, wasm);
	if (scene.kind !== 'game') throw new Error(`${name} is not a game scene`);
	return scene;
}

const types = (events: readonly GameEvent[]) => events.map((e) => e.type);
const idOf = (name: string) => map.find((c) => c.name === name)!.id;

describe('scene catalogue', () => {
	it('contains every required scene', () => {
		for (const name of [
			'lobby',
			'local-setup',
			'board',
			'hand',
			'outbreak',
			'epidemic',
			'cure',
			'eradicated',
			'won',
			'lost-outbreaks',
			'lost-cubes',
			'lost-deck'
		]) {
			expect(isSceneName(name), name).toBe(true);
		}
		expect(isSceneName('nope')).toBe(false);
		expect(isSceneName(null)).toBe(false);
	});

	it('marks the two UI-only scenes as page scenes', () => {
		expect(buildScene('lobby', wasm).kind).toBe('lobby');
		expect(buildScene('local-setup', wasm).kind).toBe('local-setup');
	});

	it('only event scenes carry events to replay', () => {
		for (const name of SCENE_NAMES) {
			const scene = buildScene(name, wasm);
			if (scene.kind === 'game') {
				expect(scene.events.length > 0, name).toBe(EVENT_SCENES.includes(name));
				scene.engine?.dispose();
			}
		}
	});

	it('has a lobby fixture that fits its room', () => {
		const slots = LAB_LOBBY.players.map((p) => p.slot);
		expect(new Set(slots).size).toBe(slots.length);
		expect(Math.max(...slots)).toBeLessThan(LAB_LOBBY.max_players);
		expect(LAB_LOBBY.players.find((p) => p.slot === LAB_LOBBY.creator)?.name).toBe(LAB_LOBBY_SESSION.name);
	});
});

describe.each(SCENE_NAMES.filter((n) => n !== 'lobby' && n !== 'local-setup'))('scene %s', (name) => {
	it('builds structurally valid views and events', () => {
		const scene = game(name);
		expect(validateView(scene.before)).toEqual([]);
		expect(validateView(scene.after)).toEqual([]);
		expect(validateEvents(scene.events)).toEqual([]);
		expect(scene.before.viewer).toBe(scene.seat);
		expect(scene.after.viewer).toBe(scene.seat);
		expect(scene.names.length).toBe(scene.after.players.length);
		scene.engine?.dispose();
	});

	it('is deterministic', () => {
		const a = game(name);
		const b = game(name);
		expect(b.after).toEqual(a.after);
		expect(b.events).toEqual(a.events);
		a.engine?.dispose();
		b.engine?.dispose();
	});

	it('gives the log a batch that follows its history', () => {
		const scene = game(name);
		const batch = sceneBatch(scene);
		expect(batch.id).toBeGreaterThan(scene.history.at(-1)!.id);
		expect(batch.events).toBe(scene.events);
		scene.engine?.dispose();
	});
});

describe('real-engine scenes', () => {
	it('board: four players, spread out, with stations and cubes', () => {
		const s = game('board');
		const v = s.after;
		expect(v.players).toHaveLength(4);
		expect(new Set(v.players.map((p) => p.location)).size).toBe(4);
		expect(stationCount(v)).toBeGreaterThanOrEqual(3);
		expect(v.cities.filter((c) => c.cubes.some((n) => n > 0)).length).toBeGreaterThanOrEqual(12);
		expect(v.waiting).toEqual({ type: 'Actions', player: s.seat });
		expect(v.legal.length).toBeGreaterThan(0);
		expect(s.engine).not.toBeNull();
		s.engine?.dispose();
	});

	it('hand: the viewer holds seven cards including an event card', () => {
		const s = game('hand');
		const me = s.after.players[s.seat];
		expect(me.hand).toHaveLength(7);
		expect(hasEventCard(s.after, s.seat)).toBe(true);
		expect(s.after.waiting.type).toBe('Actions');
		expect(s.after.event_offers.length).toBeGreaterThan(0);
		s.engine?.dispose();
	});

	it('discard: the engine waits for a hand-size discard', () => {
		const s = game('discard');
		expect(s.after.waiting).toEqual({ type: 'Discard', player: s.seat });
		expect(s.after.players[s.seat].hand).toHaveLength(8);
		expect(s.after.legal.length).toBeGreaterThan(0);
		s.engine?.dispose();
	});

	it('live scenes accept a real action', () => {
		const s = game('board');
		const reply = s.engine!.apply(s.seat, { type: 'EndActions' }, null);
		expect(reply.ok).toBe(true);
		s.engine?.dispose();
	});
});

describe('event scenes', () => {
	it('outbreak: an outbreak spreads to neighbours and triggers another', () => {
		const s = game('outbreak');
		const kinds = types(s.events);
		const first = kinds.indexOf('Outbreak');
		expect(first).toBeGreaterThan(-1);
		expect(kinds.slice(first + 1)).toContain('CubePlaced');
		expect(kinds.filter((k) => k === 'Outbreak').length).toBeGreaterThanOrEqual(2);
		const outbreaks = s.events.filter((e) => e.type === 'Outbreak');
		expect(new Set(outbreaks.map((e) => e.city)).size).toBe(outbreaks.length);
		expect(outbreaks[0].city).toBe(idOf('Paris'));
		expect(s.before.outbreaks).toBeGreaterThanOrEqual(3);
		expect(s.after.outbreaks).toBeGreaterThanOrEqual(5);
		expect(s.after.outbreaks).toBeLessThanOrEqual(6);
		expect(s.after.outbreaks).toBe(s.before.outbreaks + outbreaks.length);
		expect(s.after.outcome).toBeNull();
	});

	it('epidemic: the four epidemic events fire in order and the rate rises', () => {
		const s = game('epidemic');
		const kinds = types(s.events).filter((k) => k.startsWith('Epidemic'));
		expect(kinds).toEqual(['EpidemicDrawn', 'EpidemicIncrease', 'EpidemicInfect', 'EpidemicIntensify']);
		expect(s.after.infection_rate_index).toBe(s.before.infection_rate_index + 1);
		expect(s.after.infection_rate).toBeGreaterThan(s.before.infection_rate);
		expect(s.after.epidemics_drawn).toBe(s.before.epidemics_drawn + 1);
		const infected = s.events.find((e) => e.type === 'EpidemicInfect');
		expect(infected?.type === 'EpidemicInfect' && s.after.cities[infected.city].cubes[1]).toBe(3);
		expect(s.events.filter((e) => e.type === 'CubePlaced').length).toBeGreaterThanOrEqual(3);
	});

	it('cure: Blue is discovered with Yellow already cured', () => {
		const s = game('cure');
		const e = s.events.find((x) => x.type === 'CureDiscovered');
		expect(e).toMatchObject({ type: 'CureDiscovered', color: 'Blue' });
		expect(e?.type === 'CureDiscovered' && e.cards).toHaveLength(5);
		expect(s.before.cures).toEqual(['Uncured', 'Cured', 'Uncured', 'Uncured']);
		expect(s.after.cures).toEqual(['Cured', 'Cured', 'Uncured', 'Uncured']);
		expect(s.after.outcome).toBeNull();
	});

	it('eradicated: the last Yellow cube is removed', () => {
		const s = game('eradicated');
		expect(types(s.events)).toEqual(['Treated', 'Eradicated']);
		expect(s.before.cures[1]).toBe('Cured');
		expect(s.after.cures[1]).toBe('Eradicated');
		expect(s.after.cities.every((c) => c.cubes[1] === 0)).toBe(true);
		expect(s.after.supply[1]).toBe(24);
	});

	for (const [name, action] of [
		['cure', { type: 'DiscoverCure', color: 'Blue' }],
		['eradicated', { type: 'Treat', color: 'Yellow' }]
	] as const) {
		it(`${name}: the spent action is an undoable step, as the engine records it`, () => {
			const s = game(name);
			expect(s.after.actions_left).toBe(s.before.actions_left - 1);
			expect(s.after.plan).toMatchObject({
				undoable: s.before.plan.undoable + 1,
				barrier: null,
				next_undo: { actor: s.seat, action }
			});
			expect(s.after.legal.map((a) => a.type)).toEqual(expect.arrayContaining(['Undo', 'Reset', 'EndActions']));
		});
	}

	it('won: the fourth cure ends the game in victory', () => {
		const s = game('won');
		expect(types(s.events)).toEqual(['CureDiscovered', 'Won']);
		expect(s.after.outcome).toBe('Won');
		expect(s.after.cures.every((c) => c !== 'Uncured')).toBe(true);
		expect(s.before.outcome).toBeNull();
	});

	it('lost-outbreaks: the eighth outbreak ends the game', () => {
		const s = game('lost-outbreaks');
		expect(s.after.outbreaks).toBe(8);
		expect(s.after.outcome).toEqual({ Lost: { reason: 'OutbreaksReached8' } });
		expect(types(s.events).at(-1)).toBe('Lost');
		expect(s.before.outbreaks).toBe(6);
	});

	it('lost-cubes: placing a Red cube with none left ends the game', () => {
		const s = game('lost-cubes');
		expect(s.before.supply[3]).toBe(1);
		expect(s.after.supply[3]).toBe(0);
		expect(cubesOnMap(s.before)).toBeGreaterThanOrEqual(23);
		expect(s.after.outcome).toEqual({ Lost: { reason: { CubesExhausted: { color: 'Red' } } } });
		expect(types(s.events).at(-1)).toBe('Lost');
	});

	it('lost-deck: an empty player deck ends the game', () => {
		const s = game('lost-deck');
		expect(s.after.outcome).toEqual({ Lost: { reason: 'PlayerDeckExhausted' } });
		expect(types(s.events)).toEqual(['Lost']);
	});
});
