// Replay bundles: the format the server's `/api/replays/{ref}` and the local engine both produce.
// See `pandemic-core/src/replay.rs`.

import type {
	CityId,
	GameConfig,
	GameEvent,
	Outcome,
	PlayerAction,
	PlayerCard,
	PlayerView
} from '#lib/play/types.ts';
import type { LogBatch } from '#lib/game/log.ts';

export interface Scored {
	action: PlayerAction;
	score: number;
}

/** Why a bot chose its action. */
export interface Annotation {
	candidates: Scored[];
	note: string;
}

export interface ReplaySeat {
	seat: number;
	display_name: string;
	account_id?: string;
	bot_strategy?: string;
	bot_strategy_version?: number;
}

/** The spectator view plus the hidden deck orders (empty until the game is over). */
export type RevealedView = PlayerView & {
	infection_deck: CityId[];
	player_deck: PlayerCard[];
	forecast_cards?: CityId[];
};

export interface ReplayStep {
	idx: number;
	actor_seat?: number;
	action?: PlayerAction;
	label: string;
	annotation?: Annotation;
	events: GameEvent[];
	view_after: RevealedView;
}

export interface ReplayBundle {
	replay_format: number;
	game: string;
	rules_rev: number;
	engine_build: string;
	/** Decimal string (a u64 does not fit a JS number). */
	seed: string;
	/** Whether deck orders are included (only once the game is over). */
	revealed: boolean;
	header: { seats: ReplaySeat[]; config: GameConfig; outcome: Outcome | null };
	steps: ReplayStep[];
}

/** Light structural check of untrusted JSON (an imported file or an HTTP body). */
export function parseBundle(raw: string): ReplayBundle {
	let v: unknown;
	try {
		v = JSON.parse(raw);
	} catch {
		throw new Error('This file is not JSON.');
	}
	const b = v as Partial<ReplayBundle> | null;
	if (!b || typeof b !== 'object' || b.game !== 'pandemic') {
		throw new Error('This is not a Pandemic replay.');
	}
	if (typeof b.replay_format !== 'number' || b.replay_format > 1) {
		throw new Error('This replay was made by a newer version of the game.');
	}
	if (
		!Array.isArray(b.steps) ||
		b.steps.length === 0 ||
		!b.header ||
		!Array.isArray(b.header.seats) ||
		b.steps.some((s) => !s || typeof s !== 'object' || !s.view_after || !Array.isArray(s.events))
	) {
		throw new Error('This replay is incomplete.');
	}
	return b as ReplayBundle;
}

export interface TurnStart {
	step: number;
	turn: number;
	seat: number;
}

/** Step indices where a new turn starts, for the "jump to turn" list. */
export function turnStarts(bundle: ReplayBundle): TurnStart[] {
	const out: TurnStart[] = [];
	let last = -1;
	bundle.steps.forEach((s, i) => {
		const v = s.view_after;
		if (v.turn_number !== last) {
			last = v.turn_number;
			out.push({ step: i, turn: v.turn_number, seat: v.turn });
		}
	});
	return out;
}

/** Steps during which an Epidemic card was drawn. */
export function epidemicSteps(bundle: ReplayBundle): number[] {
	return bundle.steps.flatMap((s, i) => (s.events.some((e) => e.type === 'EpidemicDrawn') ? [i] : []));
}

export function outcomeText(outcome: Outcome | null): string {
	if (outcome === null) return 'Unfinished';
	if (outcome === 'Won') return 'Won';
	const r = outcome.Lost.reason;
	return `Lost (${typeof r === 'string' ? r : `CubesExhausted, ${r.CubesExhausted.color}`})`;
}

export function seatName(bundle: ReplayBundle, seat: number | undefined | null): string {
	if (seat === undefined || seat === null) return 'Setup';
	const s = bundle.header.seats.find((x) => x.seat === seat);
	return s ? s.display_name : `Seat ${seat + 1}`;
}

/** Name of the bot strategy at `seat`, if a bot played it. */
export function seatBot(bundle: ReplayBundle, seat: number | undefined | null): string | null {
	if (seat === undefined || seat === null) return null;
	return bundle.header.seats.find((x) => x.seat === seat)?.bot_strategy ?? null;
}

export function downloadBundle(bundle: ReplayBundle, name = 'pandemic-replay.json') {
	const blob = new Blob([JSON.stringify(bundle)], { type: 'application/json' });
	const url = URL.createObjectURL(blob);
	const a = document.createElement('a');
	a.href = url;
	a.download = name;
	a.click();
	setTimeout(() => URL.revokeObjectURL(url), 1000);
}

// Hand-off from the game screen to the replay viewer. Kept in memory (client-side navigation keeps
// modules alive): a bundle holds a full view per step and can be too big for sessionStorage.
let stashed: ReplayBundle | null = null;

export function stashReplay(bundle: ReplayBundle) {
	stashed = bundle;
}

/** The bundle handed over by `stashReplay`, once. */
export function takeStashedReplay(): ReplayBundle | null {
	const b = stashed;
	stashed = null;
	return b;
}
/** The event-log batches as they stood after `step` (the newest `limit` steps). */
export function batchesUpTo(bundle: ReplayBundle, step: number, limit = 60): LogBatch[] {
	const end = Math.min(Math.max(step, 0), bundle.steps.length - 1);
	const out: LogBatch[] = [];
	for (let i = Math.max(0, end - limit + 1); i <= end; i++) {
		const s = bundle.steps[i];
		if (s.events.length > 0) out.push({ id: i + 1, actor: s.actor_seat ?? null, events: s.events });
	}
	return out;
}
/** Short text for a bot's candidate action. `city` names a city id. */
export function actionSummary(a: PlayerAction, city: (id: CityId) => string): string {
	switch (a.type) {
		case 'Move':
			return `${a.mv.type === 'OpsExpert' ? 'Ops move' : a.mv.type} to ${city(a.mv.to)}${a.target !== undefined ? ` (pawn ${a.target + 1})` : ''}`;
		case 'BuildStation':
			return a.remove_from === null ? 'Build a station' : `Build a station (moving ${city(a.remove_from)})`;
		case 'Treat':
			return `Treat ${a.color}`;
		case 'ShareKnowledge':
			return `Share ${city(a.city)} (seat ${a.giver + 1} → seat ${a.receiver + 1})`;
		case 'DiscoverCure':
			return `Cure ${a.color}`;
		case 'TakeEvent':
			return `Take ${a.event}`;
		case 'EndActions':
			return 'End actions';
		case 'PlayEvent':
			return `Play ${a.play.type}`;
		case 'Discard':
			return a.card.type === 'City' ? `Discard ${city(a.card.value)}` : `Discard ${a.card.type === 'Event' ? a.card.value : 'Epidemic'}`;
		case 'ForecastOrder':
			return `Forecast: ${a.order.map(city).join(', ')}`;
		case 'PassWindow':
			return 'Pass';
		default:
			return a.type;
	}
}