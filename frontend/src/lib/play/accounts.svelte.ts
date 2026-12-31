// Optional shared-accounts sign-in. Active only when `/api/meta` reports an accounts service;
// otherwise every call here is a no-op and online play works exactly as without accounts.
import { AccountsClient, type AccountState } from '@danteb/accounts-client';
import { meta, myRooms, type MyRoom } from './rest-client';
import { SignInNeeded } from './session';

const isSignedOut = (error: unknown) => (error as { code?: unknown } | null)?.code === 'signed_out';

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
				const client = new AccountsClient({ game: 'pandemic' });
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

	/** Accounts answered and nobody is signed in, unlike while connecting or unavailable. */
	get signedOut(): boolean {
		return this.state?.status === 'ready' && !this.account;
	}

	/** Rated rooms need a full (not guest) account. */
	get canRate(): boolean {
		return this.ratedRooms && this.account?.kind === 'full';
	}

	/**
	 * A game token for REST calls, or `undefined` to go by name: without a known account nothing is
	 * lost by that. A known account that cannot be confirmed throws instead of losing its seat.
	 */
	async bearer(): Promise<string | undefined> {
		await this.init();
		const account = this.account;
		if (!this.client || (!account && this.state?.status === 'unavailable')) return undefined;
		try {
			return await this.client.getToken('game');
		} catch (e) {
			if (!account && !this.account) return undefined;
			throw new Error(
				isSignedOut(e)
					? 'You are signed out. Sign in, or try again to play with just a name.'
					: 'Your account could not be reached. Try again in a moment.'
			);
		}
	}

	/** A game token for exactly this account, to open a seat it holds. */
	async tokenOf(account: string, force = false): Promise<string> {
		await this.init();
		if (!this.client) throw new Error('Your account could not be reached. Try again in a moment.');
		const token = await this.client.getToken('game', force).catch((e: unknown) => {
			throw isSignedOut(e) ? new SignInNeeded() : e;
		});
		if (this.account?.id !== account) throw new SignInNeeded();
		return token;
	}

	/** Whether `account` still has a place in the room; it must be signed in. */
	async holds(code: string, account: string): Promise<boolean> {
		return (await this.seatIn(code, account)) !== undefined;
	}

	/** The place `account` has in the room, if any; it must be signed in. */
	async seatIn(code: string, account: string): Promise<MyRoom | undefined> {
		return (await myRooms(await this.tokenOf(account))).find((r) => r.room_code === code);
	}

	/** Resolves once the accounts service has answered, or cannot be reached. */
	async #settled(): Promise<void> {
		await this.init();
		const client = this.client;
		if (!client) return;
		await new Promise<void>((resolve) => {
			const check = () => {
				if (client.getState().status === 'connecting') return;
				stop();
				resolve();
			};
			const stop = client.subscribe(check);
			check();
		});
	}

	/** The account and a game token; without an answer from accounts after `ms`, neither. */
	async identify(ms: number): Promise<{ account: AccountState['account']; token: string | undefined }> {
		const late = new Promise<undefined>((resolve) => setTimeout(resolve, ms));
		await Promise.race([this.#settled(), late]);
		const token = this.account ? await this.bearer() : undefined;
		return { account: this.account, token };
	}

	/** Seats this account holds on the server, for resuming on another device. */
	async rooms(): Promise<MyRoom[]> {
		try {
			const token = await this.bearer();
			return token ? await myRooms(token) : [];
		} catch {
			return [];
		}
	}
}

export const accounts = new Accounts();
