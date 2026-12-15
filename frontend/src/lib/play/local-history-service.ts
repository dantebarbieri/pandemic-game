import { accounts } from './accounts.svelte.ts';
import { LocalHistoryQueue } from './local-history.ts';

const fullAccount = () => (accounts.account?.kind === 'full' ? accounts.account : null);

/** The app's queue of finished local games waiting to be saved to the signed-in account's history. */
export const localHistory = new LocalHistoryQueue({
	storage: () => (typeof localStorage === 'undefined' ? null : localStorage),
	fetch: (input, init) => fetch(input, init),
	token: async (force) => (fullAccount() && accounts.client ? accounts.client.getToken('game', force) : undefined),
	account: () => fullAccount()?.id ?? null,
	now: () => Date.now()
});
