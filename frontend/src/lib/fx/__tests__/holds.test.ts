import { describe, expect, it } from 'vitest';
import { computeHolds, cubeKey, shownCubes, shownLocation, shownStation } from '../holds';
import type { Cue } from '../types';
import { CITIES, makeView } from './fixtures';

let id = 0;
const base = { at: 0, dur: 100 };
const c = <T extends Omit<Cue, 'id' | 'at' | 'dur'>>(cue: T) => ({ id: ++id, ...base, ...cue }) as unknown as Cue;

const view = makeView({
	outbreaks: 3,
	cities: CITIES.map((_, i) => ({
		cubes: i === 1 ? [2, 0, 0, 0] : [0, 0, 0, 0],
		station: i === 0 || i === 1
	})),
	players: [
		{ role: 'Medic', location: 3, hand: [], hand_size: 0, stored_event: null },
		{ role: 'Scientist', location: 1, hand: null, hand_size: 0, stored_event: null }
	]
});

describe('computeHolds', () => {
	it('keeps a pawn at its starting city until its first pending glide, and marks active glides', () => {
		const pending = [
			c({ kind: 'glide', player: 0, from: 1, to: 2, route: 'walk' }),
			c({ kind: 'glide', player: 0, from: 2, to: 3, route: 'walk' })
		];
		const holds = computeHolds(pending, [], view);
		expect(shownLocation(holds, view, 0)).toBe(1);
		expect(shownLocation(holds, view, 1)).toBe(1);

		const active = [c({ kind: 'glide', player: 0, from: 1, to: 2, route: 'walk' })];
		const mid = computeHolds(pending.slice(1), active, view);
		expect(mid.gliding.has(0)).toBe(true);
		expect(mid.pawns.has(0)).toBe(false);
	});

	it('shows cube counts as they were before pending drops and pops', () => {
		const pending = [
			c({ kind: 'drop', city: 1, color: 'Blue', index: 1 }),
			c({ kind: 'pop', city: 2, color: 'Yellow', from: 0, count: 2 })
		];
		const holds = computeHolds(pending, [], view);
		expect(shownCubes(holds, view, 1, 0)).toBe(1);
		expect(shownCubes(holds, view, 2, 1)).toBe(2);
		expect(shownCubes(holds, view, 0, 0)).toBe(0);
		expect(holds.cubes.get(cubeKey(1, 'Blue'))).toBe(1);
	});

	it('never shows a negative or more than three cubes', () => {
		const pending = [1, 2, 3].map((i) => c({ kind: 'drop', city: 0, color: 'Red', index: i - 1 }));
		expect(shownCubes(computeHolds(pending, [], view), view, 0, 3)).toBe(0);
		const many = [c({ kind: 'pop', city: 1, color: 'Blue', from: 0, count: 3 })];
		expect(shownCubes(computeHolds(many, [], view), view, 1, 0)).toBe(3);
	});

	it('undoes pending station changes newest first', () => {
		const pending = [
			c({ kind: 'station', city: 1, removedFrom: 0 }),
			c({ kind: 'station', city: 2, removedFrom: 1 })
		];
		const holds = computeHolds(pending, [], makeView({ cities: CITIES.map((_, i) => ({ cubes: [0, 0, 0, 0], station: i === 2 })) }));
		expect(holds.stations.get(2)).toBe(false);
		expect(holds.stations.get(1)).toBe(false);
		expect(holds.stations.get(0)).toBe(true);
		expect(shownStation(holds, view, 3)).toBe(false);
	});

	it('rolls the outbreak counter back for pending counter cues and tracks waiting cities', () => {
		const pending = [c({ kind: 'counter', value: 2 }), c({ kind: 'counter', value: 3 }), c({ kind: 'ripple', city: 3, color: 'Black', value: 3 })];
		const holds = computeHolds(pending, [], view);
		expect(holds.outbreaks).toBe(1);
		expect(holds.waiting.has(3)).toBe(true);
		expect(computeHolds([], [], view).outbreaks).toBe(3);
	});
});
