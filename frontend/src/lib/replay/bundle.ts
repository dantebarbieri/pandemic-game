// Replay bundles: the format the server's `/api/replays/{ref}` and the local engine both produce.
// See `pandemic-core/src/replay.rs`.

import { patientFetch } from '#lib/play/rest-client.ts';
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
import type { SeatBot } from '#lib/play/bot-info.svelte.ts';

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
	/**
	 * Decimal string (a u64 does not fit a JS number). Missing from the public copy of a game that
	 * ended early: it would give away the draw piles.
	 */
	seed?: string;
	/** Whether deck orders are included (only once the game is over). */
	revealed: boolean;
	header: { seats: ReplaySeat[]; config: GameConfig; outcome: Outcome | null };
	steps: ReplayStep[];
}

/** Replay formats this build can show. */
export const SUPPORTED_REPLAY_FORMATS = [1];
/** Rules revisions whose recorded views this build can show (`GameHistory::RULES_REV`). */
export const SUPPORTED_RULES_REVS = [1, 2];

export const UNSUPPORTED_REPLAY_MESSAGE = "This replay was recorded by an older version and can't be played here";

/** A Pandemic replay this build cannot show; `raw` is the original JSON, for download. */
export class UnsupportedReplayError extends Error {
	constructor(
		readonly raw: string,
		message = UNSUPPORTED_REPLAY_MESSAGE
	) {
		super(message);
		this.name = 'UnsupportedReplayError';
	}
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
	const newer = (v: unknown, supported: number[]) => typeof v === 'number' && v > Math.max(...supported);
	if (newer(b.replay_format, SUPPORTED_REPLAY_FORMATS) || newer(b.rules_rev, SUPPORTED_RULES_REVS)) {
		throw new UnsupportedReplayError(raw, 'This replay was made by a newer version of the game.');
	}
	if (
		typeof b.replay_format !== 'number' ||
		!SUPPORTED_REPLAY_FORMATS.includes(b.replay_format) ||
		(typeof b.rules_rev === 'number' && !SUPPORTED_RULES_REVS.includes(b.rules_rev))
	) {
		throw new UnsupportedReplayError(raw);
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

/**
 * The bot in each seat at `step`, `null` for a person. The header does not name a bot that stood in
 * for a person, but only bots explain their moves, so the seat's last move tells.
 */
export function seatBots(bundle: ReplayBundle, step: number): (SeatBot | null)[] {
	const bots = bundle.header.seats.map((_, seat): SeatBot | null => {
		const strategy = bundle.header.seats.find((x) => x.seat === seat)?.bot_strategy;
		return strategy ? { strategy } : null;
	});
	const settled = bots.map((b) => b !== null);
	for (let i = Math.min(step, bundle.steps.length - 1); i >= 0 && settled.includes(false); i--) {
		const { actor_seat: seat, annotation } = bundle.steps[i];
		if (seat === undefined || settled[seat]) continue;
		settled[seat] = true;
		if (annotation) bots[seat] = { strategy: null, standIn: true };
	}
	return bots;
}

export function downloadBundle(bundle: ReplayBundle | string, name = 'pandemic-replay.json') {
	const json = typeof bundle === 'string' ? bundle : JSON.stringify(bundle);
	const blob = new Blob([json], { type: 'application/json' });
	const url = URL.createObjectURL(blob);
	const a = document.createElement('a');
	a.href = url;
	a.download = name;
	a.click();
	setTimeout(() => URL.revokeObjectURL(url), 1000);
}

/** What fetching a server replay came to. */
export type ReplayLoad =
	| { kind: 'ok'; bundle: ReplayBundle }
	| { kind: 'unsupported'; raw: string; message: string }
	| { kind: 'signin' }
	| { kind: 'unavailable' }
	| { kind: 'error'; message: string };

/**
 * Fetch `GET {server}/api/replays/{ref}`. A game with signed-in players answers 404 unless
 * `bearer` is a game token of one of them, so a 404 without a token asks to sign in when
 * `canSignIn`; otherwise the replay is unavailable (missing, live, or not this account's).
 */
export async function loadReplay(
	server: string,
	ref: string,
	opts: { bearer?: string; canSignIn: boolean; fetch?: typeof fetch }
): Promise<ReplayLoad> {
	const doFetch = opts.fetch ?? fetch;
	let res: Response;
	try {
		const headers: HeadersInit = opts.bearer ? { Authorization: `Bearer ${opts.bearer}` } : {};
		res = await patientFetch(`${server}/api/replays/${encodeURIComponent(ref)}`, { headers }, doFetch);
	} catch (e) {
		return {
			kind: 'error',
			message: e instanceof Error ? e.message : String(e)
		};
	}
	if (res.status === 404) {
		return !opts.bearer && opts.canSignIn ? { kind: 'signin' } : { kind: 'unavailable' };
	}
	if (!res.ok) return { kind: 'error', message: `The server answered ${res.status}.` };
	const raw = await res.text();
	try {
		return { kind: 'ok', bundle: parseBundle(raw) };
	} catch (e) {
		if (e instanceof UnsupportedReplayError) return { kind: 'unsupported', raw: e.raw, message: e.message };
		return {
			kind: 'error',
			message: e instanceof Error ? e.message : String(e)
		};
	}
}

/** The public copy of a game: a bundle in which only the sharer and the bots keep their names. */
export type SharedReplay = ReplayBundle & { shared_by: number };

/** What opening a shared link came to; `data` is whether the server still has the game as JSON. */
export type SharedLoad =
	| { kind: 'ok'; replay: SharedReplay; by: string }
	| { kind: 'stopped' }
	| { kind: 'unplayable'; data: boolean }
	| { kind: 'error'; message: string };

export const sharedDataUrl = (server: string, token: string) => `${server}/api/shared/${encodeURIComponent(token)}`;

/** Fetch `GET {server}/api/shared/{token}`, which needs no account. */
export async function loadShared(server: string, token: string, send: typeof fetch = fetch): Promise<SharedLoad> {
	let raw: string;
	try {
		const res = await patientFetch(sharedDataUrl(server, token), { credentials: 'omit' }, send);
		if (res.status === 404) return { kind: 'stopped' };
		if (res.status === 422) return { kind: 'unplayable', data: false };
		if (res.status === 429) return { kind: 'error', message: 'Too many tries. Please wait a few minutes.' };
		if (!res.ok) return { kind: 'error', message: `The server answered ${res.status}. Try again in a moment.` };
		raw = await res.text();
	} catch {
		return { kind: 'error', message: 'Could not reach the game server. Check your connection and try again.' };
	}
	try {
		const replay = parseBundle(raw) as SharedReplay;
		return { kind: 'ok', replay, by: seatName(replay, replay.shared_by) };
	} catch {
		return { kind: 'unplayable', data: true };
	}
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
			return a.card.type === 'City'
				? `Discard ${city(a.card.value)}`
				: `Discard ${a.card.type === 'Event' ? a.card.value : 'Epidemic'}`;
		case 'ForecastOrder':
			return `Forecast: ${a.order.map(city).join(', ')}`;
		case 'PassWindow':
			return 'Pass';
		default:
			return a.type;
	}
}
