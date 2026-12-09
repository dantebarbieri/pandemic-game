// While cues are still waiting to play, the board shows the state from before them instead of
// the final one the view already holds. This works out those overrides.

import type { CityId, Color, PlayerId, PlayerView } from '#lib/play/types.ts';
import { COLORS } from '#lib/play/types.ts';
import type { Cue } from './types';

export interface Holds {
	/** Where a pawn still stands, for pawns whose move has not started. */
	pawns: Map<PlayerId, CityId>;
	/** Pawns being drawn mid-glide by the effects layer. */
	gliding: Set<PlayerId>;
	/** Cube counts (0-3) to show instead of the view's, keyed by `city:colorIndex`. */
	cubes: Map<string, number>;
	/** Station presence to show instead of the view's. */
	stations: Map<CityId, boolean>;
	/** Outbreak count to show. */
	outbreaks: number;
	/** Cities that a not-yet-played cue is about; their highlight rings wait for the cue. */
	waiting: Set<CityId>;
}

export function cubeKey(city: CityId, color: Color): string {
	return `${city}:${COLORS.indexOf(color)}`;
}

const clampCubes = (n: number) => Math.max(0, Math.min(3, n));

/**
 * `pending` are cues that have not started, in chronological order; `active` are running now.
 */
export function computeHolds(pending: readonly Cue[], active: readonly Cue[], view: PlayerView): Holds {
	const holds: Holds = {
		pawns: new Map(),
		gliding: new Set(),
		cubes: new Map(),
		stations: new Map(),
		outbreaks: view.outbreaks,
		waiting: new Set()
	};

	for (const cue of active) {
		if (cue.kind === 'glide') holds.gliding.add(cue.player);
	}

	const cubeDelta = new Map<string, number>();
	for (const cue of pending) {
		switch (cue.kind) {
			case 'glide':
				if (!holds.pawns.has(cue.player) && !holds.gliding.has(cue.player)) holds.pawns.set(cue.player, cue.from);
				holds.waiting.add(cue.to);
				break;
			case 'drop': {
				const key = cubeKey(cue.city, cue.color);
				cubeDelta.set(key, (cubeDelta.get(key) ?? 0) - 1);
				holds.waiting.add(cue.city);
				break;
			}
			case 'pop': {
				const key = cubeKey(cue.city, cue.color);
				cubeDelta.set(key, (cubeDelta.get(key) ?? 0) + cue.count);
				holds.waiting.add(cue.city);
				break;
			}
			case 'counter':
				holds.outbreaks = Math.max(0, holds.outbreaks - 1);
				break;
			case 'station':
			case 'card':
			case 'ripple':
			case 'shield':
				holds.waiting.add(cue.city);
				break;
			default:
				break;
		}
	}

	for (const [key, delta] of cubeDelta) {
		const [city, ci] = key.split(':').map(Number);
		holds.cubes.set(key, clampCubes((view.cities[city]?.cubes[ci] ?? 0) + delta));
	}

	// Undo station changes newest first, so a station built and then removed ends where it began.
	for (let i = pending.length - 1; i >= 0; i--) {
		const cue = pending[i];
		if (cue.kind !== 'station') continue;
		holds.stations.set(cue.city, false);
		if (cue.removedFrom !== null) holds.stations.set(cue.removedFrom, true);
	}
	return holds;
}

export function shownCubes(holds: Holds, view: PlayerView, city: CityId, colorIndex: number): number {
	return holds.cubes.get(`${city}:${colorIndex}`) ?? view.cities[city]?.cubes[colorIndex] ?? 0;
}

export function shownStation(holds: Holds, view: PlayerView, city: CityId): boolean {
	return holds.stations.get(city) ?? view.cities[city]?.station ?? false;
}

export function shownLocation(holds: Holds, view: PlayerView, seat: PlayerId): CityId {
	return holds.pawns.get(seat) ?? view.players[seat]?.location ?? 0;
}
