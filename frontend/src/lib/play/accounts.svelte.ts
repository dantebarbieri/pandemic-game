// Optional shared-accounts sign-in. Active only when `/api/meta` reports an accounts service;
// otherwise every call here is a no-op and online play works exactly as without accounts.
import { AccountsClient, type AccountState } from '@danteb/accounts-client';
import { meta, myRooms, type MyRoom } from './rest-client';

class Accounts {
	client = $state.raw<AccountsClient | null>(null);
	state = $state.raw<AccountState | null>(null);
	/** The server accepts rated rooms (`PANDEMIC_RATED_ROOMS`). */
	ratedRooms = $state(false);
	#init: Promise<void> | null = null;

	/** Read `/api/meta` once and start the accounts client if the server uses one. */
	init(): Promise<void> {
		this.#init ??= meta()
			.then((m) => {
				if (!m.accounts || typeof window === 'undefined') return;
				const client = new AccountsClient({ origin: m.accounts.public_url });
				this.ratedRooms = m.accounts.rated_rooms;
				this.client = client;
				this.state = client.getState();
				client.subscribe(() => (this.state = client.getState()));
				void client.start();
			})
			.catch(() => {
				this.#init = null;
			});
		return this.#init;
	}

	get account() {
		return this.state?.account ?? null;
	}

	/** Rated rooms need a full (not guest) account. */
	get canRate(): boolean {
		return this.ratedRooms && this.account?.kind === 'full';
	}

	/** A game token for REST calls, or `undefined` when not signed in or accounts are down. */
	async bearer(): Promise<string | undefined> {
		if (!this.client || !this.account) return undefined;
		try {
			return await this.client.getToken('game');
		} catch {
			return undefined;
		}
	}

	/** Seats this account holds on the server, for resuming on another device. */
	async rooms(): Promise<MyRoom[]> {
		const token = await this.bearer();
		if (!token) return [];
		try {
			return await myRooms(token);
		} catch {
			return [];
		}
	}
}

export const accounts = new Accounts();
