import { existsSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { UNSUPPORTED_REPLAY_MESSAGE, UnsupportedReplayError, loadReplay, loadShared, parseBundle } from '../bundle';

const bundle = (over: Record<string, unknown> = {}) =>
	JSON.stringify({
		replay_format: 1,
		game: 'pandemic',
		rules_rev: 2,
		engine_build: 'test',
		seed: '1',
		revealed: true,
		header: { seats: [], config: {}, outcome: null },
		steps: [{ idx: 0, label: 'Setup', events: [], view_after: {} }],
		...over
	});

/** A fake `fetch` answering `status` with `body`, recording the headers it got. */
function server(status: number, body = '') {
	const seen: { url: string; auth: string | null }[] = [];
	const f = (async (url: string, init?: RequestInit) => {
		seen.push({ url, auth: new Headers(init?.headers).get('Authorization') });
		return new Response(status === 404 ? 'not found' : body, { status });
	}) as typeof fetch;
	return { f, seen };
}

describe('parseBundle', () => {
	it('rejects older formats and rules with the download fallback', () => {
		for (const over of [{ replay_format: 0 }, { rules_rev: 0 }]) {
			const raw = bundle(over);
			let err: unknown;
			try {
				parseBundle(raw);
			} catch (e) {
				err = e;
			}
			expect(err).toBeInstanceOf(UnsupportedReplayError);
			expect((err as UnsupportedReplayError).message).toBe(UNSUPPORTED_REPLAY_MESSAGE);
			expect((err as UnsupportedReplayError).raw).toBe(raw);
		}
	});

	it('rejects newer formats as unsupported too', () => {
		expect(() => parseBundle(bundle({ replay_format: 9 }))).toThrow(UnsupportedReplayError);
		expect(() => parseBundle(bundle({ rules_rev: 99 }))).toThrow(UnsupportedReplayError);
	});

	it('accepts the current format', () => {
		expect(parseBundle(bundle()).rules_rev).toBe(2);
	});
});

describe('loadReplay', () => {
	it('sends the game token and shows the bundle', async () => {
		const { f, seen } = server(200, bundle());
		const res = await loadReplay('http://s', 'abc', {
			bearer: 'tok',
			canSignIn: true,
			fetch: f
		});
		expect(res.kind).toBe('ok');
		expect(seen[0]).toEqual({
			url: 'http://s/api/replays/abc',
			auth: 'Bearer tok'
		});
	});

	it('asks to sign in on a 404 without a token', async () => {
		const { f, seen } = server(404);
		expect((await loadReplay('http://s', 'abc', { canSignIn: true, fetch: f })).kind).toBe('signin');
		expect(seen[0].auth).toBeNull();
	});

	it('is unavailable on a 404 when signed in or without accounts', async () => {
		const { f } = server(404);
		expect(
			(
				await loadReplay('http://s', 'abc', {
					bearer: 't',
					canSignIn: true,
					fetch: f
				})
			).kind
		).toBe('unavailable');
		expect((await loadReplay('http://s', 'abc', { canSignIn: false, fetch: f })).kind).toBe('unavailable');
	});

	it('offers the JSON of an unsupported replay', async () => {
		const raw = bundle({ rules_rev: 0 });
		const { f } = server(200, raw);
		const res = await loadReplay('http://s', 'abc', {
			canSignIn: false,
			fetch: f
		});
		expect(res).toEqual({
			kind: 'unsupported',
			raw,
			message: UNSUPPORTED_REPLAY_MESSAGE
		});
	});
});

describe('/replay/[id] route', () => {
	it('passes the id to the viewer', () => {
		const path = fileURLToPath(new URL('../../../routes/replay/[id]/+page.svelte', import.meta.url));
		expect(existsSync(path)).toBe(true);
		expect(readFileSync(path, 'utf8')).toContain('<ReplayView id={page.params.id} />');
	});
});

describe('loadShared', () => {
	const seats = [
		{ seat: 0, display_name: 'Player 1' },
		{ seat: 1, display_name: 'Ada' }
	];

	it('opens the public copy without a token and says who shared it', async () => {
		const { f, seen } = server(200, bundle({ shared_by: 1, header: { seats, config: {}, outcome: 'Won' } }));
		expect(await loadShared('https://x', 'abc', f)).toMatchObject({ kind: 'ok', by: 'Ada' });
		expect(seen).toEqual([{ url: 'https://x/api/shared/abc', auth: null }]);
	});

	it('tells a dead link, another version and a failing server apart', async () => {
		expect(await loadShared('', 't', server(404).f)).toEqual({ kind: 'stopped' });
		expect(await loadShared('', 't', server(422).f)).toEqual({ kind: 'unplayable', data: false });
		expect(await loadShared('', 't', server(200, bundle({ rules_rev: 99 })).f)).toEqual({ kind: 'unplayable', data: true });
		for (const status of [429, 500]) expect((await loadShared('', 't', server(status).f)).kind).toBe('error');
		const down = (() => Promise.reject(new TypeError('down'))) as unknown as typeof fetch;
		expect((await loadShared('', 't', down)).kind).toBe('error');
	});
});
