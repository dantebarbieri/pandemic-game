import type { ReplayBundle } from './bundle.ts';

export const marks = { Brilliant: '◆', Great: '★', Best: '✓', Close: '≈', Inaccuracy: '?!', Mistake: '?', Blunder: '??' };
export type Grade = keyof typeof marks;
export const grades = Object.keys(marks) as Grade[];

export interface Choice {
	grade: Grade;
	step: number;
	turn: number;
	seat: number;
	played: string;
	alternative: string;
	gap: number;
	reason: string;
}

export interface Review {
	moves: Choice[];
	draws: number;
	matches: number;
	expected: number;
}

/** Exclude names, accounts, deck snapshots, outcome and bot annotations. */
export function reviewHistory(b: ReplayBundle): string {
	if (!b.revealed || !b.header.outcome || b.rules_rev !== 2) throw new Error('Unsupported replay');
	return JSON.stringify({
		rules: b.rules_rev,
		config: b.header.config,
		actions: b.steps.slice(1).map(({ actor_seat, action }) => ({ actor: actor_seat, action }))
	});
}

/** Equal-weight linear fit to bot means. See docs/postgame-review.md. */
export function estimate(moves: readonly Choice[]) {
	if (moves.length < 12 || new Set(moves.map(m => m.turn)).size < 4) return null;
	const regret = moves.reduce((sum, m) => sum + Math.min(150, Math.max(0, m.gap)), 0) / moves.length;
	if (!Number.isFinite(regret) || regret > 15.588 + 2 * 9.033) return null;
	const rating = Math.round(Math.max(1456, Math.min(1566, 1618.042 - 10.77175 * regret)));
	// Whole seat-games are the sampling unit; actions in a turn are correlated.
	const spread = Math.ceil(2 * 81.05);
	return { rating, lower: rating - spread, upper: rating + spread };
}

export function trend(ref: string, b: ReplayBundle, report: Review, id: string) {
	if (!/^[\da-f]{8}-(?:[\da-f]{4}-){3}[\da-f]{12}$/i.test(ref) || 'shared_by' in b || !b.revealed || !b.header.outcome) return null;
	const seat = b.header.seats.find(s => s.account_id === id && !s.bot_strategy)?.seat;
	if (seat === undefined || b.steps.some(s => s.actor_seat === seat && s.annotation)) return null;
	const own = report.moves.filter(m => m.seat === seat);
	const elo = estimate(own);
	return elo && { seat, version: 'planner-seat-v1', decisions: own.length, ...elo };
}
