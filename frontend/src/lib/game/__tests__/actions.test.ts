import { describe, expect, it } from 'vitest';
import {
	buildChoices,
	cureCandidates,
	cureColors,
	cureSize,
	destinationsFor,
	groupLegal,
	matchCure,
	movablePawns,
	moveLabel,
	moveOptions,
	shareChoices,
	sortHand,
	type MoveAction
} from '../actions';
import type { ActionOf, Color, PlayerAction, PlayerCard } from '#lib/play/types.ts';

const city = (value: number): PlayerCard => ({ type: 'City', value });
const colorOf = (id: number): Color => (['Blue', 'Yellow', 'Black', 'Red'] as const)[id % 4];

describe('groupLegal', () => {
	it('sorts the compact legal list into buckets', () => {
		const legal: PlayerAction[] = [
			{ type: 'Move', target: 0, mv: { type: 'Drive', to: 3 } },
			{ type: 'Treat', color: 'Red' },
			{ type: 'BuildStation', remove_from: null },
			{ type: 'EndActions' },
			{ type: 'PassWindow' },
			{ type: 'Approve' },
			{ type: 'ForecastOrder', order: [2, 1] }
		];
		const g = groupLegal(legal);
		expect(g.moves).toHaveLength(1);
		expect(g.treats).toHaveLength(1);
		expect(g.builds).toHaveLength(1);
		expect(g.canEnd).toBe(true);
		expect(g.canPassWindow).toBe(true);
		expect(g.canApprove).toBe(true);
		expect(g.canDecline).toBe(false);
		expect(g.forecastOrder?.order).toEqual([2, 1]);
	});

	it('is empty for an empty list', () => {
		const g = groupLegal([]);
		expect(g.moves).toEqual([]);
		expect(g.canEnd).toBe(false);
		expect(g.forecastOrder).toBeNull();
	});
});

describe('moveOptions', () => {
	const moves: MoveAction[] = [
		{ type: 'Move', target: 1, mv: { type: 'Charter', to: 9 } },
		{ type: 'Move', target: 1, mv: { type: 'Drive', to: 9 } },
		{ type: 'Move', target: 1, mv: { type: 'OpsExpert', to: 12, discard: 5 } }
	];

	it('expands the Operations Expert flight to every city card in hand', () => {
		const opts = moveOptions(moves, [city(5), city(6), { type: 'Event', value: 'Airlift' }]);
		const ops = opts.filter((o) => o.mv.type === 'OpsExpert');
		expect(ops.map((o) => (o.mv.type === 'OpsExpert' ? o.mv.discard : -1)).sort()).toEqual([5, 6]);
	});

	it('drops an Operations flight that only duplicates a direct flight', () => {
		const withDirect: MoveAction[] = [
			{ type: 'Move', target: 1, mv: { type: 'Direct', to: 5 } },
			{ type: 'Move', target: 1, mv: { type: 'OpsExpert', to: 5, discard: 6 } }
		];
		const opts = moveOptions(withDirect, [city(5), city(6)]);
		const ops = opts.filter((o) => o.mv.type === 'OpsExpert');
		expect(ops.map((o) => (o.mv.type === 'OpsExpert' ? o.mv.discard : -1))).toEqual([6]);
	});

	it('keeps the engine representative when the hand is hidden', () => {
		const opts = moveOptions(moves, null);
		expect(opts.filter((o) => o.mv.type === 'OpsExpert')).toHaveLength(1);
	});

	it('orders cheap moves before card-spending ones', () => {
		const opts = moveOptions(moves, [city(5)]);
		expect(opts[0].mv.type).toBe('Drive');
		expect(opts.at(-1)?.mv.type).toBe('OpsExpert');
	});

	it('drops card-spending moves when a free route reaches the same city', () => {
		const opts = moveOptions(
			[
				{ type: 'Move', target: 1, mv: { type: 'Charter', to: 9 } },
				{ type: 'Move', target: 1, mv: { type: 'Direct', to: 9 } },
				{ type: 'Move', target: 1, mv: { type: 'Drive', to: 9 } },
				{ type: 'Move', target: 1, mv: { type: 'Charter', to: 4 } },
				{ type: 'Move', target: 2, mv: { type: 'Charter', to: 9 } }
			],
			[city(9)]
		);
		expect(opts.map((o) => `${o.target}:${o.mv.type}:${o.mv.to}`)).toEqual([
			'1:Drive:9',
			'1:Charter:4',
			'2:Charter:9'
		]);
	});

	it('groups options by destination for one pawn', () => {
		const opts = moveOptions(
			[
				...moves,
				{ type: 'Move', target: 1, mv: { type: 'Charter', to: 7 } },
				{ type: 'Move', target: 1, mv: { type: 'Direct', to: 7 } },
				{ type: 'Move', target: 2, mv: { type: 'Drive', to: 9 } }
			],
			[city(5)]
		);
		const dest = destinationsFor(opts, 1);
		expect(dest.get(9)).toHaveLength(1);
		expect(dest.get(7)).toHaveLength(2);
		expect(dest.get(12)).toHaveLength(1);
		expect(destinationsFor(opts, 2).get(9)).toHaveLength(1);
		expect(movablePawns(moves.concat({ type: 'Move', target: 0, mv: { type: 'Drive', to: 1 } }))).toEqual([0, 1]);
	});
});

describe('moveLabel', () => {
	it('names the card a flight costs', () => {
		expect(moveLabel({ type: 'Direct', to: 4 }, 7).cost).toBe(4);
		expect(moveLabel({ type: 'Charter', to: 4 }, 7).cost).toBe(7);
		expect(moveLabel({ type: 'Drive', to: 4 }, 7).cost).toBeNull();
	});
});

describe('cures', () => {
	const cures: ActionOf<'DiscoverCure'>[] = [
		{ type: 'DiscoverCure', color: 'Red', cards: [3, 7, 11, 15, 19] },
		{ type: 'DiscoverCure', color: 'Red', cards: [3, 7, 11, 15, 23] },
		{ type: 'DiscoverCure', color: 'Blue', cards: [0, 4, 8, 12, 16] }
	];

	it('lists candidates, colors and sizes', () => {
		expect(cureCandidates(cures, 'Red')).toEqual([3, 7, 11, 15, 19, 23]);
		expect(cureColors(cures)).toEqual(['Red', 'Blue']);
		expect(cureSize(cures, 'Blue')).toBe(5);
		expect(cureSize(cures, 'Black')).toBe(0);
	});

	it('matches a selection regardless of order', () => {
		expect(matchCure(cures, 'Red', [23, 15, 11, 7, 3])?.cards).toEqual([3, 7, 11, 15, 23]);
		expect(matchCure(cures, 'Red', [3, 7, 11, 15])).toBeNull();
		expect(matchCure(cures, 'Blue', [3, 7, 11, 15, 19])).toBeNull();
	});
});

describe('share and build choices', () => {
	it('labels the direction from the viewer', () => {
		const shares: ActionOf<'ShareKnowledge'>[] = [
			{ type: 'ShareKnowledge', giver: 0, receiver: 2, city: 5 },
			{ type: 'ShareKnowledge', giver: 2, receiver: 0, city: 8 }
		];
		const out = shareChoices(shares, 0);
		expect(out.map((c) => [c.direction, c.partner])).toEqual([
			['give', 2],
			['take', 2]
		]);
	});

	it('separates a plain build from relocations', () => {
		const builds: ActionOf<'BuildStation'>[] = [
			{ type: 'BuildStation', remove_from: null },
			{ type: 'BuildStation', remove_from: 4 },
			{ type: 'BuildStation', remove_from: 9 }
		];
		const { plain, relocations } = buildChoices(builds);
		expect(plain?.remove_from).toBeNull();
		expect(relocations.map((b) => b.remove_from)).toEqual([4, 9]);
		expect(buildChoices([]).plain).toBeNull();
	});
});

describe('sortHand', () => {
	it('groups city cards by color, then events, then epidemics', () => {
		const hand: PlayerCard[] = [
			{ type: 'Epidemic' },
			{ type: 'Event', value: 'Forecast' },
			city(7),
			city(4),
			city(1)
		];
		const sorted = sortHand(hand, colorOf);
		expect(sorted.map((c) => c.type)).toEqual(['City', 'City', 'City', 'Event', 'Epidemic']);
		const cityIds = sorted.flatMap((c) => (c.type === 'City' ? [c.value] : []));
		expect(cityIds).toEqual([4, 1, 7]);
	});
});
