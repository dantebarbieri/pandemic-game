// Verified history for games played entirely in the browser (`/play?mode=local`): a finished game
// is queued in localStorage before it is sent to `POST /api/history/local`, so it survives a
// closed tab or a lost connection. See "Browser-played games" in game-accounts `docs/history.md`.

import { BASE } from '#lib/paths.ts';
import { DEFAULT_SERVER_URL } from './rest-client';
import type { StorageLike } from './session';

export const LOCAL_HISTORY_KEY = 'pandemic:local-history';
export const MAX_QUEUED = 50;
const BASE_DELAY_MS = 30_000;
const MAX_DELAY_MS = 60 * 60_000;

export interface LocalSubmission {
	schema: 1;
	client_game_id: string;
	rules_rev: number;
	engine_build: string;
	started_at: string;
	ended_at: string;
	human_seat: number;
	record: { history: unknown; seats: { name: string; bot: string | null }[] };
}

export interface QueuedSubmission {
	id: string;
	/** The account that played it; only that account may send it. */
	account: string;
	/** The exact JSON body, so a resend is byte-for-byte the same submission. */
	body: string;
	queuedAt: number;
	attempts: number;
	nextAt: number;
}

export interface LocalHistoryDeps {
	storage: () => StorageLike | null;
	fetch: typeof fetch;
	/** A game token for the signed-in account; `force` skips any cached token. */
	token: (force: boolean) => Promise<string | undefined>;
	/** The signed-in full account's id, or `null`. */
	account: () => string | null;
	now: () => number;
	base?: string;
}

type Outcome = 'sent' | 'drop' | 'retry';

/**
 * The seat credited to the signed-in account (`human_seat`) in a game with at least one
 * person-controlled seat: the person-controlled seat that moved last in this tab, else the first
 * person-controlled seat. Every seat shares the team result, so the choice only decides which role
 * the account is listed with; the other person-controlled seats are reported as anonymous.
 * `null` when every seat is a computer teammate.
 */
export function pickHumanSeat(bots: readonly (string | null)[], lastActed: number | null): number | null {
	if (lastActed !== null && bots[lastActed] === null) return lastActed;
	const first = bots.findIndex((b) => b === null);
	return first < 0 ? null : first;
}

export class LocalHistoryQueue {
	/** Replay links of games saved this session, by `client_game_id`. */
	saved = new Map<string, string>();
	onsaved: ((id: string, replayUrl: string) => void) | null = null;
	#deps: LocalHistoryDeps;
	#flushing: Promise<void> | null = null;

	constructor(deps: LocalHistoryDeps) {
		this.#deps = deps;
	}

	read(): QueuedSubmission[] {
		try {
			const raw = this.#deps.storage()?.getItem(LOCAL_HISTORY_KEY);
			const v: unknown = raw ? JSON.parse(raw) : [];
			return Array.isArray(v)
				? v.filter(
						(e): e is QueuedSubmission =>
							!!e && typeof e.id === 'string' && typeof e.body === 'string' && typeof e.account === 'string'
					)
				: [];
		} catch {
			return [];
		}
	}

	#write(entries: QueuedSubmission[]) {
		try {
			this.#deps.storage()?.setItem(LOCAL_HISTORY_KEY, JSON.stringify(entries));
		} catch {
			// Storage full or blocked: nothing more can be done for this game.
		}
	}

	#update(id: string, change: (e: QueuedSubmission) => QueuedSubmission | null) {
		const entries = this.read().flatMap((e) => {
			if (e.id !== id) return [e];
			const next = change(e);
			return next ? [next] : [];
		});
		this.#write(entries);
	}

	/** Save the submission (before anything is sent), then send it in the background. */
	enqueue(sub: LocalSubmission): void {
		const account = this.#deps.account();
		if (!account) return;
		const entries = this.read();
		if (entries.some((e) => e.id === sub.client_game_id)) return;
		entries.push({
			id: sub.client_game_id,
			account,
			body: JSON.stringify(sub),
			queuedAt: this.#deps.now(),
			attempts: 0,
			nextAt: 0
		});
		entries.sort((a, b) => a.queuedAt - b.queuedAt);
		this.#write(entries.slice(-MAX_QUEUED));
		void this.flush();
	}

	/** Send every due submission of the signed-in account. `force` ignores the backoff. */
	flush(force = false): Promise<void> {
		this.#flushing ??= this.#flush(force).finally(() => (this.#flushing = null));
		return this.#flushing;
	}

	async #flush(force: boolean) {
		const account = this.#deps.account();
		if (!account) return;
		const now = this.#deps.now();
		for (const entry of this.read()) {
			if (entry.account !== account || (!force && entry.nextAt > now)) continue;
			const outcome = await this.#send(entry);
			if (outcome === 'retry') {
				const delay = Math.min(MAX_DELAY_MS, BASE_DELAY_MS * 2 ** entry.attempts);
				this.#update(entry.id, (e) => ({
					...e,
					attempts: e.attempts + 1,
					nextAt: this.#deps.now() + delay
				}));
			} else {
				this.#update(entry.id, () => null);
			}
		}
	}

	async #send(entry: QueuedSubmission): Promise<Outcome> {
		let res = await this.#post(entry, false);
		if (res === 'unauthorized') res = await this.#post(entry, true);
		if (res === 'unauthorized' || res === 'retry') return 'retry';
		if (res instanceof Response) {
			if (res.ok) {
				const body = (await res.json().catch(() => null)) as { status?: string; local_ref?: string } | null;
				if ((body?.status === 'stored' || body?.status === 'duplicate') && body.local_ref) {
					// `replay_url` in the answer leaves out the base path, which the server does not know.
					const url = `${BASE}/replay/${encodeURIComponent(body.local_ref)}`;
					this.saved.set(entry.id, url);
					this.onsaved?.(entry.id, url);
				}
				return 'sent';
			}
			if (res.status === 409 || res.status === 422) return 'drop';
		}
		return 'retry';
	}

	async #post(entry: QueuedSubmission, force: boolean): Promise<Response | 'unauthorized' | 'retry'> {
		const token = await this.#deps.token(force).catch(() => undefined);
		if (!token) return 'unauthorized';
		let res: Response;
		try {
			res = await this.#deps.fetch(`${this.#deps.base ?? DEFAULT_SERVER_URL}/api/history/local`, {
				method: 'POST',
				headers: { 'content-type': 'application/json', authorization: `Bearer ${token}` },
				body: entry.body
			});
		} catch {
			return 'retry';
		}
		if (res.status === 401) return 'unauthorized';
		if (res.status === 429 || res.status >= 500) return 'retry';
		return res;
	}

	/** Retry on `online` and when the tab becomes visible; also try once now. */
	start(env: Pick<Window, 'addEventListener' | 'removeEventListener'> & { document?: Document }): () => void {
		const retry = () => void this.flush();
		const visible = () => {
			if (!env.document || env.document.visibilityState === 'visible') retry();
		};
		env.addEventListener('online', retry);
		env.document?.addEventListener('visibilitychange', visible);
		retry();
		return () => {
			env.removeEventListener('online', retry);
			env.document?.removeEventListener('visibilitychange', visible);
		};
	}
}
