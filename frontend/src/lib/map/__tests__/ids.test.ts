import { describe, expect, it } from 'vitest';
import {
	DEFAULT_PROJECTION,
	PROJECTION_IDS,
	PROJECTION_LABELS,
	PROJECTION_STORAGE_KEY,
	isProjectionId,
	readStoredProjection,
	writeStoredProjection
} from '../ids';

function memoryStorage(initial: Record<string, string> = {}) {
	const data = new Map(Object.entries(initial));
	return {
		getItem: (k: string) => data.get(k) ?? null,
		setItem: (k: string, v: string) => void data.set(k, v),
		data
	};
}

describe('projection ids', () => {
	it('lists the four maps with the labels the toolbar shows', () => {
		expect([...PROJECTION_IDS]).toEqual(['classic', 'mercator', 'equal-earth', 'globe']);
		expect(PROJECTION_IDS.map((id) => PROJECTION_LABELS[id])).toEqual(['Classic', 'Mercator', 'Equal Earth', 'Globe']);
	});

	it('never defaults to the globe', () => {
		expect(PROJECTION_IDS).toContain(DEFAULT_PROJECTION);
		expect(DEFAULT_PROJECTION).not.toBe('globe');
	});

	it('only accepts known ids', () => {
		expect(isProjectionId('mercator')).toBe(true);
		expect(isProjectionId('Mercator')).toBe(false);
		expect(isProjectionId('')).toBe(false);
		expect(isProjectionId(null)).toBe(false);
		expect(isProjectionId(3)).toBe(false);
	});
});

describe('stored projection', () => {
	it('uses the key the e2e tests preselect', () => {
		expect(PROJECTION_STORAGE_KEY).toBe('pandemic:map-projection');
	});

	it('round-trips a choice', () => {
		const storage = memoryStorage();
		expect(writeStoredProjection('equal-earth', storage)).toBe(true);
		expect(storage.data.get(PROJECTION_STORAGE_KEY)).toBe('equal-earth');
		expect(readStoredProjection(storage)).toBe('equal-earth');
	});

	it('falls back to the default for a missing or corrupt value', () => {
		expect(readStoredProjection(memoryStorage())).toBe(DEFAULT_PROJECTION);
		expect(readStoredProjection(memoryStorage({ [PROJECTION_STORAGE_KEY]: 'flat-earth' }))).toBe(DEFAULT_PROJECTION);
		expect(readStoredProjection(memoryStorage({ [PROJECTION_STORAGE_KEY]: '{"id":"globe"}' }))).toBe(DEFAULT_PROJECTION);
	});

	it('keeps working when storage throws or does not exist', () => {
		const broken = {
			getItem: () => {
				throw new Error('denied');
			},
			setItem: () => {
				throw new Error('quota');
			}
		};
		expect(readStoredProjection(broken)).toBe(DEFAULT_PROJECTION);
		expect(writeStoredProjection('globe', broken)).toBe(false);
		expect(readStoredProjection(null)).toBe(DEFAULT_PROJECTION);
		expect(writeStoredProjection('globe', null)).toBe(false);
	});
});
