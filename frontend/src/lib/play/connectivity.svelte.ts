// Browser connectivity as a hint only: `navigator.onLine` can say "online" behind a dead network
// (captive portal, no route), so it is never proof that a room socket works. It is used to show
// the offline banner early and to refuse sends that cannot succeed.

export interface ConnectivityEnv {
	navigator: { onLine: boolean };
	addEventListener(type: 'online' | 'offline', listener: () => void): void;
	removeEventListener(type: 'online' | 'offline', listener: () => void): void;
}

export class Connectivity {
	/** Optimistic until the browser says otherwise. */
	online = $state(true);
	#stop: (() => void) | null = null;

	/** Idempotent; call once from the root layout. Returns a function that stops listening. */
	start(env: ConnectivityEnv | undefined = typeof window === 'undefined' ? undefined : window): () => void {
		if (!env) return () => {};
		if (this.#stop) return this.#stop;
		const sync = () => {
			this.online = env.navigator.onLine;
		};
		sync();
		env.addEventListener('online', sync);
		env.addEventListener('offline', sync);
		this.#stop = () => {
			env.removeEventListener('online', sync);
			env.removeEventListener('offline', sync);
			this.#stop = null;
		};
		return this.#stop;
	}
}

export const connectivity = new Connectivity();
