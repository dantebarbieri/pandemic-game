import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ContainerLike, RegistrationLike, WorkerLike } from '../update.svelte';

async function fresh() {
	vi.resetModules();
	vi.stubGlobal('$state', (value: unknown) => value);
	return await import('../update.svelte');
}

afterEach(() => vi.unstubAllGlobals());

function worker(state = 'installed') {
	const listeners: (() => void)[] = [];
	const w: WorkerLike & { fire(): void; sent: unknown[] } = {
		state,
		sent: [],
		postMessage(m) {
			this.sent.push(m);
		},
		addEventListener(_t, l) {
			listeners.push(l);
		},
		fire() {
			listeners.forEach((l) => l());
		}
	};
	return w;
}

function setup(controller: unknown) {
	let found: () => void = () => {};
	let changed: () => void = () => {};
	const reg: RegistrationLike & { installing: WorkerLike | null; waiting: WorkerLike | null } = {
		waiting: null,
		installing: null,
		addEventListener: (_t, l) => (found = l),
		update: () => Promise.resolve()
	};
	const container: ContainerLike = {
		controller,
		register: () => Promise.resolve(reg),
		addEventListener: (_t, l) => (changed = l)
	};
	return { reg, container, found: () => found(), changed: () => changed() };
}

describe('PwaUpdate', () => {
	it('stays quiet on the first install (nothing to update from)', async () => {
		const { PwaUpdate } = await fresh();
		const s = setup(null);
		const u = new PwaUpdate();
		await u.start({ container: s.container });
		const next = worker();
		s.reg.installing = next;
		s.found();
		next.fire();
		expect(u.registered).toBe(true);
		expect(u.waiting).toBe(false);
	});

	it('offers the update when a new worker installs under a controlled page', async () => {
		const { PwaUpdate } = await fresh();
		const s = setup({});
		const u = new PwaUpdate();
		await u.start({ container: s.container });
		const next = worker();
		s.reg.installing = next;
		s.found();
		next.fire();
		expect(u.waiting).toBe(true);
		u.dismiss();
		expect(u.waiting).toBe(false);
	});

	it('also offers a worker that was already waiting at load', async () => {
		const { PwaUpdate } = await fresh();
		const s = setup({});
		s.reg.waiting = worker();
		const u = new PwaUpdate();
		await u.start({ container: s.container });
		expect(u.waiting).toBe(true);
	});

	it('asks to skip waiting only on apply, and reloads exactly once', async () => {
		const { PwaUpdate } = await fresh();
		const s = setup({});
		const w = worker();
		s.reg.waiting = w;
		const reload = vi.fn();
		const u = new PwaUpdate();
		await u.start({ container: s.container, reload });
		expect(w.sent).toEqual([]);
		s.changed();
		expect(reload).not.toHaveBeenCalled();
		u.apply();
		expect(w.sent).toEqual([{ type: 'SKIP_WAITING' }]);
		s.changed();
		s.changed();
		expect(reload).toHaveBeenCalledTimes(1);
	});

	it('survives a failed registration', async () => {
		const { PwaUpdate } = await fresh();
		const s = setup({});
		s.container.register = () => Promise.reject(new Error('nope'));
		vi.spyOn(console, 'warn').mockImplementation(() => {});
		const u = new PwaUpdate();
		await u.start({ container: s.container });
		expect(u.registered).toBe(false);
	});
});

describe('shouldRegister', () => {
	it('registers in production on secure origins, and in dev only when opted in', async () => {
		const { shouldRegister } = await fresh();
		const base = { dev: false, secure: true, hasWorker: true, devOptIn: false };
		expect(shouldRegister(base)).toBe(true);
		expect(shouldRegister({ ...base, secure: false })).toBe(false);
		expect(shouldRegister({ ...base, hasWorker: false })).toBe(false);
		expect(shouldRegister({ ...base, dev: true })).toBe(false);
		expect(shouldRegister({ ...base, dev: true, devOptIn: true })).toBe(true);
	});
});
