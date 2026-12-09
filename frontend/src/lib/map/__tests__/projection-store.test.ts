import { afterEach, describe, expect, it, vi } from 'vitest';
import { DEFAULT_PROJECTION, PROJECTION_STORAGE_KEY } from '../ids';

function fakeStorage(initial?: string) {
	const data = new Map<string, string>(initial === undefined ? [] : [[PROJECTION_STORAGE_KEY, initial]]);
	return { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v), data };
}

async function freshStore() {
	vi.resetModules();
	// Vitest does not run the Svelte compiler on .svelte.ts files, so give the rune a plain meaning.
	vi.stubGlobal('$state', (value: unknown) => value);
	return (await import('../projection.svelte')).projection;
}

afterEach(() => vi.unstubAllGlobals());

describe('projection store', () => {
	it('starts from the saved choice', async () => {
		vi.stubGlobal('localStorage', fakeStorage('mercator'));
		expect((await freshStore()).id).toBe('mercator');
	});

	it('starts from the default when the saved value is junk', async () => {
		vi.stubGlobal('localStorage', fakeStorage('spherical-cow'));
		expect((await freshStore()).id).toBe(DEFAULT_PROJECTION);
	});

	it('saves a choice and keeps it in memory when saving fails', async () => {
		const storage = fakeStorage();
		vi.stubGlobal('localStorage', storage);
		const store = await freshStore();
		store.set('globe');
		expect(store.id).toBe('globe');
		expect(storage.data.get(PROJECTION_STORAGE_KEY)).toBe('globe');

		vi.stubGlobal('localStorage', {
			getItem: () => {
				throw new Error('denied');
			},
			setItem: () => {
				throw new Error('denied');
			}
		});
		const blocked = await freshStore();
		expect(blocked.id).toBe(DEFAULT_PROJECTION);
		blocked.set('equal-earth');
		expect(blocked.id).toBe('equal-earth');
	});

	it('follows a change made in another tab and ignores junk', async () => {
		const target = new EventTarget();
		vi.stubGlobal('window', target);
		vi.stubGlobal('localStorage', fakeStorage('classic'));
		const store = await freshStore();
		store.start();
		store.start();
		const change = (key: string | null, newValue: string | null) =>
			target.dispatchEvent(Object.assign(new Event('storage'), { key, newValue }));
		change(PROJECTION_STORAGE_KEY, 'equal-earth');
		expect(store.id).toBe('equal-earth');
		change('something-else', 'globe');
		expect(store.id).toBe('equal-earth');
		change(PROJECTION_STORAGE_KEY, 'nonsense');
		expect(store.id).toBe('classic');
	});
});
