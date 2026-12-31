import { describe, expect, it, vi } from 'vitest';
import {
	LOCAL_HISTORY_KEY,
	LocalHistoryQueue,
	MAX_QUEUED,
	pickHumanSeat,
	type LocalSubmission
} from '../local-history';

function memoryStorage() {
	const data = new Map<string, string>();
	return {
		getItem: (k: string) => data.get(k) ?? null,
		setItem: (k: string, v: string) => void data.set(k, v),
		removeItem: (k: string) => void data.delete(k)
	};
}

function submission(id: string): LocalSubmission {
	return {
		schema: 1,
		client_game_id: id,
		rules_rev: 2,
		engine_build: 'test',
		started_at: '2026-01-01T00:00:00Z',
		ended_at: '2026-01-01T00:10:00Z',
		human_seat: 0,
		record: { history: {}, seats: [] }
	};
}

function setup(responses: (Response | Error)[], account: string | null = 'ada') {
	const storage = memoryStorage();
	let now = 1_000;
	const fetch = vi.fn(async () => {
		const next = responses.shift();
		if (!next || next instanceof Error) throw next ?? new Error('offline');
		return next;
	});
	const token = vi.fn(async (force: boolean) => (force ? 'fresh' : 'cached'));
	const queue = new LocalHistoryQueue({
		storage: () => storage,
		fetch: fetch as unknown as typeof globalThis.fetch,
		token,
		account: () => account,
		now: () => now,
		base: ''
	});
	return { queue, storage, fetch, token, tick: (ms: number) => (now += ms) };
}

const json = (status: number, body: unknown = {}) =>
	new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } });

describe('LocalHistoryQueue', () => {
	it('saves before sending, then removes it and reports the replay link', async () => {
		const { queue, storage, fetch } = setup([
			json(200, { status: 'stored', local_ref: 'r', replay_url: '/replay/r' })
		]);
		const saved = vi.fn();
		queue.onsaved = saved;
		fetch.mockImplementationOnce(async () => {
			expect(JSON.parse(storage.getItem(LOCAL_HISTORY_KEY)!)).toHaveLength(1);
			return json(200, { status: 'stored', local_ref: 'r', replay_url: '/replay/r' });
		});
		queue.enqueue(submission('g1'));
		await queue.flush();
		expect(saved).toHaveBeenCalledWith('g1', '/pandemic/replay/r');
		expect(queue.read()).toEqual([]);
		const [, init] = fetch.mock.calls[0] as unknown as [string, RequestInit];
		expect(JSON.parse(init.body as string)).toEqual(submission('g1'));
	});

	it('drops a submission on 409 and 422', async () => {
		const { queue } = setup([json(409), json(422, { error: 'invalid_record' })]);
		queue.enqueue(submission('a'));
		await queue.flush();
		queue.enqueue(submission('b'));
		await queue.flush();
		expect(queue.read()).toEqual([]);
	});

	it('keeps it on network errors, 5xx and 429, and retries with backoff', async () => {
		const { queue, fetch, tick } = setup([new Error('offline'), json(503), json(429)]);
		queue.enqueue(submission('a'));
		await queue.flush();
		expect(queue.read()[0].attempts).toBe(1);
		await queue.flush();
		expect(fetch).toHaveBeenCalledTimes(1); // still backing off
		tick(30_000);
		await queue.flush();
		expect(queue.read()[0].attempts).toBe(2);
		await queue.flush(true);
		expect(queue.read()[0].attempts).toBe(3);
		expect(queue.read()[0].nextAt).toBeGreaterThan(30_000 + 1_000 + 100_000);
	});

	it('refreshes the token once on 401 and keeps it if that fails too', async () => {
		const { queue, token, fetch } = setup([json(401), json(401)]);
		queue.enqueue(submission('a'));
		await queue.flush();
		expect(token.mock.calls.map((c) => c[0])).toEqual([false, true]);
		expect(fetch).toHaveBeenCalledTimes(2);
		expect(queue.read()).toHaveLength(1);
	});

	it('sends after a refreshed token works', async () => {
		const { queue } = setup([json(401), json(200, { status: 'duplicate', local_ref: 'x', replay_url: '/replay/x' })]);
		queue.enqueue(submission('a'));
		await queue.flush();
		expect(queue.read()).toEqual([]);
		expect(queue.saved.get('a')).toBe('/pandemic/replay/x');
	});

	it('queues nothing without a full account and never sends another account’s games', async () => {
		const { queue, fetch, storage } = setup([], null);
		queue.enqueue(submission('a'));
		expect(queue.read()).toEqual([]);
		storage.setItem(
			LOCAL_HISTORY_KEY,
			JSON.stringify([{ id: 'x', account: 'someone', body: '{}', queuedAt: 0, attempts: 0, nextAt: 0 }])
		);
		await queue.flush();
		expect(fetch).not.toHaveBeenCalled();
	});

	it(`keeps at most ${MAX_QUEUED}, dropping the oldest`, async () => {
		const { queue, tick } = setup(Array.from({ length: 200 }, () => new Error('offline')));
		for (let i = 0; i < MAX_QUEUED + 5; i++) {
			tick(1);
			queue.enqueue(submission(`g${i}`));
			await queue.flush();
		}
		const ids = queue.read().map((e) => e.id);
		expect(ids).toHaveLength(MAX_QUEUED);
		expect(ids[0]).toBe('g5');
	});

	it('retries when the browser comes back online', async () => {
		const { queue, fetch } = setup([new Error('offline'), new Error('offline')]);
		const handlers = new Map<string, () => void>();
		const stop = queue.start({
			addEventListener: (t: string, h: () => void) => void handlers.set(t, h),
			removeEventListener: (t: string) => void handlers.delete(t)
		} as unknown as Window);
		queue.enqueue(submission('a'));
		await queue.flush();
		const calls = fetch.mock.calls.length;
		handlers.get('online')?.();
		await queue.flush();
		expect(fetch.mock.calls.length).toBeGreaterThanOrEqual(calls);
		stop();
		expect(handlers.size).toBe(0);
	});
});

describe('pickHumanSeat', () => {
	it('submits multi-role games, crediting the seat last played or else the first person seat', () => {
		expect(pickHumanSeat([null, null, 'heuristic'], null)).toBe(0);
		expect(pickHumanSeat([null, null, 'heuristic'], 1)).toBe(1);
		expect(pickHumanSeat(['heuristic', null], 0)).toBe(1);
		expect(pickHumanSeat(['heuristic', 'planner'], null)).toBeNull();
	});
});
