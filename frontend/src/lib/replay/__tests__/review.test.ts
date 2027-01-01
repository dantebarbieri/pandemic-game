import { describe, expect, it } from 'vitest';
import { estimate, trend, type Choice, type Review } from '../review.ts';
import type { ReplayBundle } from '../bundle.ts';

const ref = '12345678-1234-4123-8123-123456789abc';
const moves = Array.from({ length: 16 }, (_, i) => ({ seat: 1, turn: 1 + 2 * Math.floor(i / 4), gap: 8 })) as Choice[];
const report: Review = { moves: [...moves, { ...moves[0], seat: 0 }], draws: 20, matches: 4, expected: 3 };
const game = {
	header: { seats: [{ seat: 1, account_id: 'owner' }], outcome: 'Won' },
	revealed: true, steps: []
} as unknown as ReplayBundle;

describe('seat review', () => {
	it('abstains on short, clustered or unsupported samples', () => {
		expect(estimate(moves.slice(0, 11))).toBeNull();
		expect(estimate(moves.map(m => ({ ...m, turn: 1 })))).toBeNull();
		expect(estimate(moves.map(m => ({ ...m, gap: 200 })))).toBeNull();
	});
	it('reports just the signed-in seat with a bounded single-game estimate', () => {
		const point = trend(ref, game, report, 'owner')!;
		expect(point).toEqual({ seat: 1, version: 'planner-seat-v1', decisions: 16, ...estimate(moves) });
		expect(point.lower).toBeLessThan(point.rating);
		expect(point.upper).toBeGreaterThan(point.rating);
		expect(estimate(moves.map(m => ({ ...m, gap: 1 })))!.rating).toBeGreaterThan(point.rating);
	});
	it('skips public, substituted, unowned, short and incomplete games', () => {
		const shared = { ...game, shared_by: 1 };
		expect(trend(ref, shared, report, 'owner')).toBeNull();
		expect(trend(ref, game, report, 'other')).toBeNull();
		expect(trend('file', game, report, 'owner')).toBeNull();
		expect(trend(ref, game, { ...report, moves: [] }, 'owner')).toBeNull();
		expect(trend(ref, { ...game, revealed: false }, report, 'owner')).toBeNull();
		const standIn = { ...game, steps: [{ actor_seat: 1, annotation: {} }] } as ReplayBundle;
		expect(trend(ref, standIn, report, 'owner')).toBeNull();
	});
});
