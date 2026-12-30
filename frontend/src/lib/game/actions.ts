// Pure helpers over `view.legal` (compact legal actions) and `view.event_offers`.

import {
	COLORS,
	type ActionOf,
	type CityId,
	type Color,
	type EventKind,
	type MoveKind,
	type MoveKindName,
	type PlayerAction,
	type PlayerCard,
	type PlayerId
} from '#lib/play/types.ts';

export type MoveAction = ActionOf<'Move'>;

export interface MoveOption {
	target: PlayerId;
	mv: MoveKind;
	action: MoveAction;
}

export interface LegalGroups {
	moves: MoveAction[];
	builds: ActionOf<'BuildStation'>[];
	treats: ActionOf<'Treat'>[];
	shares: ActionOf<'ShareKnowledge'>[];
	cures: ActionOf<'DiscoverCure'>[];
	takeEvents: ActionOf<'TakeEvent'>[];
	discards: ActionOf<'Discard'>[];
	forecastOrder: ActionOf<'ForecastOrder'> | null;
	canEnd: boolean;
	canUndo: boolean;
	canReset: boolean;
	canApprove: boolean;
	canDecline: boolean;
	canCancel: boolean;
	canPassWindow: boolean;
}

export function groupLegal(legal: readonly PlayerAction[]): LegalGroups {
	const g: LegalGroups = {
		moves: [],
		builds: [],
		treats: [],
		shares: [],
		cures: [],
		takeEvents: [],
		discards: [],
		forecastOrder: null,
		canEnd: false,
		canUndo: false,
		canReset: false,
		canApprove: false,
		canDecline: false,
		canCancel: false,
		canPassWindow: false
	};
	for (const a of legal) {
		switch (a.type) {
			case 'Move':
				g.moves.push(a);
				break;
			case 'BuildStation':
				g.builds.push(a);
				break;
			case 'Treat':
				g.treats.push(a);
				break;
			case 'ShareKnowledge':
				g.shares.push(a);
				break;
			case 'DiscoverCure':
				g.cures.push(a);
				break;
			case 'TakeEvent':
				g.takeEvents.push(a);
				break;
			case 'Discard':
				g.discards.push(a);
				break;
			case 'ForecastOrder':
				g.forecastOrder = a;
				break;
			case 'EndActions':
				g.canEnd = true;
				break;
			case 'Undo':
				g.canUndo = true;
				break;
			case 'Reset':
				g.canReset = true;
				break;
			case 'Approve':
				g.canApprove = true;
				break;
			case 'Decline':
				g.canDecline = true;
				break;
			case 'CancelRequest':
				g.canCancel = true;
				break;
			case 'PassWindow':
				g.canPassWindow = true;
				break;
			case 'PlayEvent':
				break;
		}
	}
	return g;
}

const MOVE_ORDER: Record<MoveKindName, number> = {
	Drive: 0,
	Shuttle: 1,
	Join: 2,
	Direct: 3,
	Charter: 4,
	OpsExpert: 5
};

export function cityCardIds(hand: readonly PlayerCard[] | null): CityId[] {
	return (hand ?? []).flatMap((c) => (c.type === 'City' ? [c.value] : []));
}

/** Hand order: city cards grouped by disease color, then events, then epidemics. */
export function sortHand(hand: readonly PlayerCard[], colorOf: (city: CityId) => Color): PlayerCard[] {
	const rank = (c: PlayerCard) =>
		c.type === 'City' ? COLORS.indexOf(colorOf(c.value)) * 100 + c.value : c.type === 'Event' ? 1000 : 2000;
	return [...hand].sort((a, b) => rank(a) - rank(b));
}

/**
 * Move options from the legal list. The engine lists one representative Operations Expert
 * discard per destination; any city card in hand is accepted, so offer them all.
 */
export function moveOptions(moves: readonly MoveAction[], hand: readonly PlayerCard[] | null): MoveOption[] {
	const cards = cityCardIds(hand);
	const direct = new Set(
		moves.filter((m) => m.mv.type === 'Direct').map((m) => `${m.target}:${m.mv.to}`)
	);
	const out: MoveOption[] = [];
	for (const action of moves) {
		const mv = action.mv;
		if (mv.type === 'OpsExpert') {
			for (const discard of cards.length ? cards : [mv.discard]) {
				// Spending the destination's own card is just a direct flight.
				if (discard === mv.to && direct.has(`${action.target}:${mv.to}`)) continue;
				const expanded: MoveKind = { type: 'OpsExpert', to: mv.to, discard };
				out.push({
					target: action.target,
					mv: expanded,
					action: { type: 'Move', target: action.target, mv: expanded }
				});
			}
		} else {
			out.push({ target: action.target, mv, action });
		}
	}
	// A free route (drive, shuttle, join) always beats spending a card to reach the same city.
	const free = new Set(out.filter((o) => !isPaid(o.mv)).map((o) => `${o.target}:${o.mv.to}`));
	return out
		.filter((o) => !isPaid(o.mv) || !free.has(`${o.target}:${o.mv.to}`))
		.sort((a, b) => MOVE_ORDER[a.mv.type] - MOVE_ORDER[b.mv.type]);
}

function isPaid(mv: MoveKind): boolean {
	return mv.type === 'Direct' || mv.type === 'Charter' || mv.type === 'OpsExpert';
}

/** Pawns the viewer may move (always includes themselves for ordinary roles). */
export function movablePawns(moves: readonly MoveAction[]): PlayerId[] {
	return [...new Set(moves.map((m) => m.target))].sort((a, b) => a - b);
}

/** Destination -> options, for one pawn. */
export function destinationsFor(options: readonly MoveOption[], target: PlayerId): Map<CityId, MoveOption[]> {
	const out = new Map<CityId, MoveOption[]>();
	for (const o of options) {
		if (o.target !== target) continue;
		const list = out.get(o.mv.to);
		if (list) list.push(o);
		else out.set(o.mv.to, [o]);
	}
	return out;
}

export interface MoveLabel {
	title: string;
	/** Card the move costs, if any. */
	cost: CityId | null;
}

export function moveLabel(mv: MoveKind, from: CityId): MoveLabel {
	switch (mv.type) {
		case 'Drive':
			return { title: 'Drive or ferry', cost: null };
		case 'Shuttle':
			return { title: 'Shuttle between stations', cost: null };
		case 'Join':
			return { title: 'Join another pawn', cost: null };
		case 'Direct':
			return { title: 'Direct flight', cost: mv.to };
		case 'Charter':
			return { title: 'Charter flight', cost: from };
		case 'OpsExpert':
			return { title: 'Operations flight', cost: mv.discard };
	}
}

/** Every distinct city card that can take part in a cure of `color`. */
export function cureCandidates(cures: readonly ActionOf<'DiscoverCure'>[], color: Color): CityId[] {
	const set = new Set<CityId>();
	for (const c of cures) if (c.color === color) for (const id of c.cards) set.add(id);
	return [...set].sort((a, b) => a - b);
}

export function cureColors(cures: readonly ActionOf<'DiscoverCure'>[]): Color[] {
	return [...new Set(cures.map((c) => c.color))];
}

/** The legal cure action that uses exactly the `selected` cards, if any. */
export function matchCure(
	cures: readonly ActionOf<'DiscoverCure'>[],
	color: Color,
	selected: readonly CityId[]
): ActionOf<'DiscoverCure'> | null {
	const key = [...selected].sort((a, b) => a - b).join(',');
	return (
		cures.find((c) => c.color === color && [...c.cards].sort((a, b) => a - b).join(',') === key) ?? null
	);
}

/** How many cards a cure of this color needs, taken from the legal list. */
export function cureSize(cures: readonly ActionOf<'DiscoverCure'>[], color: Color): number {
	return cures.find((c) => c.color === color)?.cards.length ?? 0;
}

export interface ShareChoice {
	action: ActionOf<'ShareKnowledge'>;
	direction: 'give' | 'take';
	partner: PlayerId;
}

export function shareChoices(shares: readonly ActionOf<'ShareKnowledge'>[], viewer: PlayerId): ShareChoice[] {
	return shares.map((action) => ({
		action,
		direction: action.giver === viewer ? 'give' : 'take',
		partner: action.giver === viewer ? action.receiver : action.giver
	}));
}

/** Station-building choices: `null` entries build outright, others move an existing station. */
export function buildChoices(builds: readonly ActionOf<'BuildStation'>[]): {
	plain: ActionOf<'BuildStation'> | null;
	relocations: ActionOf<'BuildStation'>[];
} {
	return {
		plain: builds.find((b) => b.remove_from === null) ?? null,
		relocations: builds.filter((b) => b.remove_from !== null)
	};
}

export function eventSet(offers: readonly { event: EventKind }[]): Set<EventKind> {
	return new Set(offers.map((o) => o.event));
}

export function sameCards(a: PlayerCard, b: PlayerCard): boolean {
	if (a.type !== b.type) return false;
	if (a.type === 'Epidemic') return true;
	return a.value === (b as typeof a).value;
}

/** The distinct cards that reaching one destination could cost; empty when the move is free. */
export function moveCosts(options: readonly MoveOption[], from: CityId): CityId[] {
	const out: CityId[] = [];
	for (const o of options) {
		const cost = moveLabel(o.mv, from).cost;
		if (cost !== null && !out.includes(cost)) out.push(cost);
	}
	return out;
}
