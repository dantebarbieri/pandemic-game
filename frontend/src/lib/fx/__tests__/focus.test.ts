import { describe, expect, it } from 'vitest';
import { cueCities } from '../focus';
import type { Cue } from '../types';

describe('cueCities', () => {
	it('names both ends of a move', () => {
		expect(cueCities({ kind: 'glide', from: 3, to: 9 } as unknown as Cue)).toEqual([3, 9]);
		expect(cueCities({ kind: 'travel', from: 1, to: 2 } as unknown as Cue)).toEqual([1, 2]);
	});

	it('names the one city of a local effect', () => {
		for (const kind of ['station', 'drop', 'pop', 'card', 'ripple', 'shield', 'ping', 'burst']) {
			expect(cueCities({ kind, city: 7 } as unknown as Cue)).toEqual([7]);
		}
	});

	it('has no place for a whole-board effect', () => {
		expect(cueCities({ kind: 'wash' } as unknown as Cue)).toBeNull();
	});
});
