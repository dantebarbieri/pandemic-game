// Service worker registration and the "update available" state machine.
//
// A new worker installs in the background and then waits. Only when the player presses Reload
// does the page ask it to take over (`SKIP_WAITING`); the one reload happens on the resulting
// `controllerchange`. The first install claims the page silently and never reloads it.

import { BASE } from '../paths.ts';

export interface WorkerLike {
	state: string;
	postMessage(message: unknown): void;
	addEventListener(type: 'statechange', listener: () => void): void;
}

export interface RegistrationLike {
	waiting: WorkerLike | null;
	installing: WorkerLike | null;
	addEventListener(type: 'updatefound', listener: () => void): void;
	update(): Promise<unknown>;
}

export interface ContainerLike {
	controller: unknown;
	register(url: string, options?: { scope?: string }): Promise<RegistrationLike>;
	addEventListener(type: 'controllerchange', listener: () => void): void;
}

export interface UpdateOptions {
	container?: ContainerLike;
	reload?: () => void;
	url?: string;
}

export class PwaUpdate {
	/** A new version is installed and waiting for the player to reload. */
	waiting = $state(false);
	/** The worker is registered (it may not control the page yet). */
	registered = $state(false);

	#worker: WorkerLike | null = null;
	#registration: RegistrationLike | null = null;
	#applying = false;
	#reload: () => void = () => {};
	#container: ContainerLike | null = null;

	async start(opts: UpdateOptions = {}): Promise<void> {
		const container =
			opts.container ??
			(typeof navigator !== 'undefined' && 'serviceWorker' in navigator
				? (navigator.serviceWorker as unknown as ContainerLike)
				: null);
		if (!container || this.#container) return;
		this.#container = container;
		this.#reload = opts.reload ?? (() => window.location.reload());
		container.addEventListener('controllerchange', () => {
			if (this.#applying) {
				this.#applying = false;
				this.#reload();
			}
		});
		try {
			this.#registration = await container.register(opts.url ?? `${BASE}/service-worker.js`, { scope: `${BASE}/` });
		} catch (e) {
			console.warn('[pwa] service worker registration failed', e);
			return;
		}
		this.registered = true;
		this.#watch(this.#registration);
	}

	#watch(reg: RegistrationLike) {
		// An update is only an update when an older worker already controls the page.
		if (reg.waiting && this.#container?.controller) this.#hold(reg.waiting);
		reg.addEventListener('updatefound', () => {
			const next = reg.installing;
			next?.addEventListener('statechange', () => {
				if (next.state === 'installed' && this.#container?.controller) this.#hold(next);
			});
		});
	}

	#hold(worker: WorkerLike) {
		this.#worker = worker;
		this.waiting = true;
	}

	/** Ask the server for a newer worker script (the browser compares bytes). */
	check(): Promise<unknown> {
		return this.#registration?.update().catch(() => undefined) ?? Promise.resolve();
	}

	/** Activate the waiting worker; the page reloads once it has taken control. */
	apply() {
		if (!this.#worker) return;
		this.#applying = true;
		this.#worker.postMessage({ type: 'SKIP_WAITING' });
	}

	/** "Later": hide the prompt; it returns with the next update. */
	dismiss() {
		this.waiting = false;
	}
}

export const pwaUpdate = new PwaUpdate();

/** Register in production builds on secure origins; in dev only when `pandemic:sw` is `dev`. */
export function shouldRegister(opts: {
	dev: boolean;
	secure: boolean;
	hasWorker: boolean;
	devOptIn: boolean;
}): boolean {
	return opts.hasWorker && opts.secure && (!opts.dev || opts.devOptIn);
}
