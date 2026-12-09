import { layoutMap } from '#lib/game/map.ts';
import type { GameEvent, MapCity, PlayerView } from '#lib/play/types.ts';
import type { TimelineContext } from '../timeline';

/** Five cities in a row-ish layout plus a wrap pair: 0-1-2 chain, 3 lonely, 4 (east) wraps to 5 (west). */
export const CITIES: MapCity[] = [
	{ id: 0, name: 'Alder', color: 'Blue', country: 'X', population: 1, density: 1, lat: 40, lon: -100, adjacent: [1] },
	{ id: 1, name: 'Birch', color: 'Blue', country: 'X', population: 1, density: 1, lat: 38, lon: -80, adjacent: [0, 2] },
	{ id: 2, name: 'Cedar', color: 'Yellow', country: 'X', population: 1, density: 1, lat: 20, lon: -70, adjacent: [1] },
	{ id: 3, name: 'Dune', color: 'Black', country: 'X', population: 1, density: 1, lat: 30, lon: 30, adjacent: [] },
	{ id: 4, name: 'Elm', color: 'Red', country: 'X', population: 1, density: 1, lat: 35, lon: 139, adjacent: [5] },
	{ id: 5, name: 'Fir', color: 'Blue', country: 'X', population: 1, density: 1, lat: 34, lon: -118, adjacent: [4] }
];

export const LAYOUT = layoutMap(CITIES);

export function makeView(patch: Partial<PlayerView> = {}): PlayerView {
	const view = {
		viewer: 0,
		outbreaks: 0,
		cities: CITIES.map((c) => ({ cubes: [0, 0, 0, 0], station: c.id === 0 })),
		cures: ['Uncured', 'Uncured', 'Uncured', 'Uncured'],
		players: [
			{ role: 'Medic', location: 0, hand: [], hand_size: 0, stored_event: null },
			{ role: 'Scientist', location: 1, hand: null, hand_size: 0, stored_event: null }
		],
		...patch
	};
	return view as unknown as PlayerView;
}

export function makeContext(view: PlayerView = makeView()): TimelineContext {
	return { cities: CITIES, view, points: LAYOUT.points };
}

