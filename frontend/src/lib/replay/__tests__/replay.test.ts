import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import {
	LocalEngine,
	listBots,
	loadWasmFromBytes,
	simulate,
	simulateReplay,
	type SimResult,
	type SimSpec,
	type WasmApi
} from '#lib/wasm.ts';
import { batchesUpTo, epidemicSteps, parseBundle, turnStarts } from '../bundle';
import { specFromParams, summarize, watchHref, wilson } from '../sim';
import { parseBots } from '#lib/play/session.ts';
import { decideBotMove } from '#lib/play/bot-thinker.ts';
import { reviewHistory, type Review } from '../review.ts';

let wasm: WasmApi;

beforeAll(async () => {
	const path = fileURLToPath(new URL('../../pkg/pandemic_wasm_bg.wasm', import.meta.url));
	wasm = await loadWasmFromBytes(readFileSync(path));
});

/** Bots play every seat until the game ends; returns the engine. */
function botGame(seed: string): LocalEngine {
	const game = LocalEngine.create(wasm, { players: 2, difficulty: 'Introductory', seed });
	const bots = [true, true];
	for (let i = 0; i < 5000; i++) {
		const seat = game.botToAct(bots);
		if (seat === null) break;
		const r = game.botMove(seat, 'heuristic', bots);
		if (!r.ok) throw new Error(JSON.stringify(r.error));
	}
	return game;
}

describe('bots', () => {
	it('lists Heuristic, Rollout and Planner', () => {
		expect(listBots(wasm).map((b) => b.strategy)).toEqual(['heuristic', 'rollout', 'planner']);
	});

	it('a move chosen from the history is the move the bot plays in place', async () => {
		const config = { players: 2, difficulty: 'Standard' as const, seed: '12' };
		const direct = LocalEngine.create(wasm, config);
		const split = LocalEngine.create(wasm, config);
		const bots = [true, true];
		for (let i = 0; i < 12; i++) {
			const seat = direct.botToAct(bots);
			if (seat === null) break;
			const strategy = i % 2 ? 'planner' : 'heuristic';
			const decision = await decideBotMove(wasm, { history: split.history(), seat, strategy, bots });
			expect(JSON.parse(decision).revision).toBe(split.revision());
			expect(split.applyBot(seat, decision)).toEqual(direct.botMove(seat, strategy, bots));
		}
		expect(split.history()).toBe(direct.history());
	});

	it('a heuristic game finishes and its bundle round-trips', () => {
		const game = botGame('7');
		expect(game.view(null).waiting.type).toBe('Finished');
		expect(game.botToAct([true, true])).toBeNull();
		const bundle = parseBundle(
			JSON.stringify(game.replayBundle([{ name: 'A', bot: 'heuristic' }, { name: 'B', bot: 'heuristic' }]))
		);
		expect(bundle.revealed).toBe(true);
		expect(bundle.header.outcome).not.toBeNull();
		expect(bundle.header.seats[0].bot_strategy).toBe('heuristic');
		expect(bundle.steps[0].action).toBeUndefined();
		expect(bundle.steps.slice(1).every((s) => s.action !== undefined)).toBe(true);
		expect(bundle.steps.some((s) => s.annotation !== undefined)).toBe(true);
		const history = reviewHistory(bundle);
		expect(history).toBe(game.history());
		const result: Review = JSON.parse(wasm.review(history));
		expect(result.moves.length).toBeGreaterThan(0);
		expect(result.moves.every(m => bundle.steps[m.step].actor_seat === m.seat && Number.isFinite(m.gap))).toBe(true);
		expect(result.draws).toBeGreaterThan(0);
		expect(() => reviewHistory({ ...bundle, revealed: false })).toThrow();

		const turns = turnStarts(bundle);
		expect(turns[0].step).toBe(0);
		expect(turns.map((t) => t.turn)).toEqual([...turns.map((t) => t.turn)].sort((a, b) => a - b));
		for (const s of epidemicSteps(bundle)) {
			expect(bundle.steps[s].events.some((e) => e.type === 'EpidemicDrawn')).toBe(true);
		}
		const last = bundle.steps.length - 1;
		const batches = batchesUpTo(bundle, last, 10);
		expect(batches.length).toBeLessThanOrEqual(10);
		expect(batches.at(-1)?.id).toBeLessThanOrEqual(last + 1);
	});

	it('the same seed and strategies give the same simulated game', () => {
		const spec = { difficulty: 'Introductory' as const, strategies: ['heuristic', 'heuristic'], seed: '99' };
		expect(simulate(wasm, spec)).toEqual(simulate(wasm, spec));
	});
});

describe('parseBundle', () => {
	it('rejects other files', () => {
		expect(() => parseBundle('nope')).toThrow(/not JSON/);
		expect(() => parseBundle('{"game":"sorry"}')).toThrow(/not a Pandemic/);
		expect(() => parseBundle('{"game":"pandemic","replay_format":2}')).toThrow(/newer/);
		expect(() => parseBundle('{"game":"pandemic","replay_format":1,"steps":[]}')).toThrow(/incomplete/);
	});
});

describe('simulator stats', () => {
	const r = (outcome: SimResult['outcome']): SimResult => ({
		seed: '1',
		outcome,
		actions: 10,
		turns: 4,
		cures: 1,
		outbreaks: 2,
		epidemics: 1
	});

	it('summarizes wins and loss reasons', () => {
		const s = summarize([r('Won'), r({ Lost: { reason: 'OutbreaksReached8' } }), r(null)]);
		expect(s.wins).toBe(1);
		expect(s.winRate).toBeCloseTo(1 / 3);
		expect(s.losses).toEqual({ OutbreaksReached8: 1, Unfinished: 1 });
		expect(s.avgTurns).toBe(4);
	});

	it('wilson interval brackets the rate', () => {
		const [lo, hi] = wilson(5, 10);
		expect(lo).toBeLessThan(0.5);
		expect(hi).toBeGreaterThan(0.5);
		expect(wilson(0, 0)).toEqual([0, 0]);
	});
});

describe('parseBots', () => {
	it('keeps known strategies and nulls the rest', () => {
		expect(parseBots(['heuristic', 'x', null, 'rollout'])).toEqual(['heuristic', null, null, 'rollout']);
		expect(parseBots('heuristic')).toEqual([]);
	});
});

describe('watching a simulated game', () => {
	it('re-simulating seed, lineup and difficulty reproduces the original game', () => {
		const specs: SimSpec[] = [
			{ difficulty: 'Introductory', strategies: ['heuristic', 'heuristic'], seed: '11' },
			{ difficulty: 'Heroic', strategies: ['heuristic', 'random', 'heuristic'], seed: '18446744073709551615' }
		];
		for (const spec of specs) {
			const original = simulate(wasm, spec);
			const spec2 = specFromParams(new URL(watchHref(spec), 'http://x').searchParams);
			expect(spec2).toEqual(spec);
			const bundle = parseBundle(JSON.stringify(simulateReplay(wasm, spec2 as SimSpec)));
			expect(bundle.seed).toBe(spec.seed);
			expect(bundle.revealed).toBe(true);
			expect(bundle.header.outcome).toEqual(original.outcome);
			expect(bundle.steps.length - 1).toBe(original.actions);
			const end = bundle.steps.at(-1)!.view_after;
			expect(end.outbreaks).toBe(original.outbreaks);
			expect(end.turn_number).toBe(original.turns);
			expect(bundle.header.seats.map((s) => s.bot_strategy)).toEqual(spec.strategies);
			expect(bundle.steps.some((s) => s.annotation !== undefined)).toBe(true);
		}
	});

	it('rejects bad watch links', () => {
		const parse = (q: string) => () => specFromParams(new URLSearchParams(q));
		expect(specFromParams(new URLSearchParams('ref=abc'))).toBeNull();
		expect(parse('seed=-1&lineup=heuristic,heuristic')).toThrow(/seed/);
		expect(parse('seed=18446744073709551616&lineup=heuristic,heuristic')).toThrow(/seed/);
		expect(parse('seed=1&difficulty=Easy&lineup=heuristic,heuristic')).toThrow(/difficulty/);
		expect(parse('seed=1&lineup=heuristic')).toThrow(/lineup/);
		expect(parse('seed=1&lineup=heuristic,genius')).toThrow(/genius/);
	});
});
