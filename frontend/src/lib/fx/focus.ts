import type { CityId } from '#lib/play/types.ts';
import type { Cue } from './types';

/** The cities an effect is about: where the camera of a globe should look. Whole-board cues have none. */
export function cueCities(cue: Cue): readonly [CityId] | readonly [CityId, CityId] | null {
	switch (cue.kind) {
		case 'glide':
		case 'travel':
			return [cue.from, cue.to];
		case 'station':
		case 'drop':
		case 'pop':
		case 'card':
		case 'ripple':
		case 'shield':
		case 'ping':
		case 'burst':
			return [cue.city];
		default:
			return null;
	}
}
