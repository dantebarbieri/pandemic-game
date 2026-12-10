// Simulator statistics: pure helpers so they can be unit tested.

import type { SimResult } from '#lib/wasm.ts';

export interface SimSummary {
	games: number;
	wins: number;
	winRate: number;
	avgTurns: number;
	avgCures: number;
	avgOutbreaks: number;
	/** Loss count per reason; unfinished games (action cap) count as "Unfinished". */
	losses: Record<string, number>;
}

export function lossKey(r: SimResult): string | null {
	const o = r.outcome;
	if (o === 'Won') return null;
	if (o === null) return 'Unfinished';
	const reason = o.Lost.reason;
	return typeof reason === 'string' ? reason : `CubesExhausted (${reason.CubesExhausted.color})`;
}

export function summarize(results: readonly SimResult[]): SimSummary {
	const n = results.length;
	const avg = (f: (r: SimResult) => number) => (n === 0 ? 0 : results.reduce((s, r) => s + f(r), 0) / n);
	const losses: Record<string, number> = {};
	let wins = 0;
	for (const r of results) {
		const key = lossKey(r);
		if (key === null) wins++;
		else losses[key] = (losses[key] ?? 0) + 1;
	}
	return {
		games: n,
		wins,
		winRate: n === 0 ? 0 : wins / n,
		avgTurns: avg((r) => r.turns),
		avgCures: avg((r) => r.cures),
		avgOutbreaks: avg((r) => r.outbreaks),
		losses
	};
}

/** 95% Wilson score interval for a win rate, as [low, high]. */
export function wilson(wins: number, games: number): [number, number] {
	if (games === 0) return [0, 0];
	const z = 1.96;
	const p = wins / games;
	const d = 1 + (z * z) / games;
	const c = (p + (z * z) / (2 * games)) / d;
	const h = (z * Math.sqrt((p * (1 - p)) / games + (z * z) / (4 * games * games))) / d;
	return [Math.max(0, c - h), Math.min(1, c + h)];
}
