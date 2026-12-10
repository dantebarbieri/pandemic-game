// Mirrors the JSON produced by `pandemic-core` (see pandemic-core/src/{action,view,state,
// types,config,legal}.rs) and by the WASM bridge. Keep field names identical to the Rust side.

export const COLORS = ['Blue', 'Yellow', 'Black', 'Red'] as const;
export type Color = (typeof COLORS)[number];

/** Index into the static city table. */
export type CityId = number;
/** Seat index in turn order. */
export type PlayerId = number;

export const ROLES = [
	'ContingencyPlanner',
	'Dispatcher',
	'Medic',
	'OperationsExpert',
	'QuarantineSpecialist',
	'Researcher',
	'Scientist'
] as const;
export type Role = (typeof ROLES)[number];

export const EVENT_KINDS = [
	'Airlift',
	'Forecast',
	'GovernmentGrant',
	'OneQuietNight',
	'ResilientPopulation'
] as const;
export type EventKind = (typeof EVENT_KINDS)[number];

export type PlayerCard =
	| { type: 'City'; value: CityId }
	| { type: 'Event'; value: EventKind }
	| { type: 'Epidemic' };

export type CureStatus = 'Uncured' | 'Cured' | 'Eradicated';
export const DIFFICULTIES = ['Introductory', 'Standard', 'Heroic'] as const;
export type Difficulty = (typeof DIFFICULTIES)[number];

export type MoveKind =
	| { type: 'Drive'; to: CityId }
	| { type: 'Direct'; to: CityId }
	| { type: 'Charter'; to: CityId }
	| { type: 'Shuttle'; to: CityId }
	| { type: 'OpsExpert'; to: CityId; discard: CityId }
	| { type: 'Join'; to: CityId };
export type MoveKindName = MoveKind['type'];

export type EventSource = 'Hand' | 'Stored';

export type EventPlay =
	| { type: 'Airlift'; target: PlayerId; to: CityId }
	| { type: 'Forecast' }
	| { type: 'GovernmentGrant'; to: CityId; remove_from: CityId | null }
	| { type: 'OneQuietNight' }
	| { type: 'ResilientPopulation'; city: CityId };

export type PlayerAction =
	| { type: 'Move'; target: PlayerId; mv: MoveKind }
	| { type: 'BuildStation'; remove_from: CityId | null }
	| { type: 'Treat'; color: Color }
	| { type: 'ShareKnowledge'; giver: PlayerId; receiver: PlayerId; city: CityId }
	| { type: 'DiscoverCure'; color: Color; cards: CityId[] }
	| { type: 'TakeEvent'; event: EventKind }
	| { type: 'EndActions' }
	| { type: 'PlayEvent'; play: EventPlay; source?: EventSource }
	| { type: 'Discard'; card: PlayerCard }
	| { type: 'Approve' }
	| { type: 'Decline' }
	| { type: 'CancelRequest' }
	| { type: 'ForecastOrder'; order: CityId[] }
	| { type: 'PassWindow' }
	| { type: 'Undo' }
	| { type: 'Reset' };

export type ActionOf<T extends PlayerAction['type']> = Extract<PlayerAction, { type: T }>;

export type WindowKind = 'BeforeInfect' | 'EpidemicIntensify';

export type LossReason =
	| 'OutbreaksReached8'
	| 'PlayerDeckExhausted'
	| { CubesExhausted: { color: Color } };

export type Outcome = 'Won' | { Lost: { reason: LossReason } };

export type PreventedBy = 'Eradicated' | 'Quarantine' | 'Medic';

export type GameEvent =
	| { type: 'GameStarted'; first_player: PlayerId; first_player_random: boolean }
	| { type: 'TurnStarted'; player: PlayerId }
	| { type: 'Moved'; player: PlayerId; by: PlayerId; from: CityId; to: CityId }
	| { type: 'StationBuilt'; city: CityId; removed_from: CityId | null }
	| { type: 'Treated'; player: PlayerId; city: CityId; color: Color; removed: number }
	| { type: 'KnowledgeShared'; giver: PlayerId; receiver: PlayerId; city: CityId }
	| { type: 'CureDiscovered'; player: PlayerId; color: Color; cards: CityId[] }
	| { type: 'Eradicated'; color: Color }
	| { type: 'CardDrawn'; player: PlayerId; card: PlayerCard }
	| { type: 'EpidemicDrawn'; player: PlayerId }
	| { type: 'EpidemicIncrease'; infection_rate: number }
	| { type: 'EpidemicInfect'; city: CityId }
	| { type: 'EpidemicIntensify' }
	| { type: 'InfectionCardDrawn'; city: CityId }
	| { type: 'CubePlaced'; city: CityId; color: Color }
	| { type: 'Prevented'; city: CityId; color: Color; by: PreventedBy }
	| { type: 'Outbreak'; city: CityId; color: Color }
	| { type: 'EventPlayed'; player: PlayerId; event: EventKind }
	| { type: 'EventStored'; player: PlayerId; event: EventKind }
	| { type: 'ForecastStarted'; player: PlayerId }
	| { type: 'ForecastDone'; player: PlayerId }
	| { type: 'Discarded'; player: PlayerId; card: PlayerCard }
	| { type: 'RequestMade'; requester: PlayerId; responder: PlayerId }
	| { type: 'RequestApproved' }
	| { type: 'RequestDeclined' }
	| { type: 'RequestCanceled' }
	/** Spelling used by replay bundles saved before the American-English rename. */
	| { type: 'RequestCancelled' }
	| { type: 'Skipped'; what: string }
	| { type: 'PlanUndone'; by: PlayerId; actor: PlayerId; action: PlayerAction }
	| { type: 'PlanReset'; by: PlayerId; steps: number; barrier: PlanBarrier | null }
	| { type: 'Won' }
	| { type: 'Lost'; reason: LossReason };

export type Waiting =
	| { type: 'Actions'; player: PlayerId }
	| { type: 'Respond'; player: PlayerId; requester: PlayerId }
	| { type: 'Discard'; player: PlayerId }
	| { type: 'Window'; kind: WindowKind; players: PlayerId[] }
	| { type: 'Forecast'; player: PlayerId }
	| { type: 'Finished'; outcome: Outcome };

/** Why earlier steps of the plan can no longer be undone. */
export interface PlanBarrier {
	actor: PlayerId;
	kind: 'Forecast';
}

export interface PlanView {
	/** Steps the active turn could still take back. */
	undoable: number;
	barrier: PlanBarrier | null;
	/** The step the next Undo would reverse. */
	next_undo: { actor: PlayerId; action: PlayerAction } | null;
}

export type ErrorKind =
	| 'GameOver'
	| 'WrongPhase'
	| 'NotYourTurn'
	| 'NoActionsLeft'
	| 'UnknownPlayer'
	| 'MissingCard'
	| 'IllegalTarget'
	| 'IllegalAction';

export interface RuleError {
	kind: ErrorKind;
	message: string;
}

export type ApplyReply = { ok: true; events: GameEvent[] } | { ok: false; error: RuleError };

/** Per-city cubes are indexed in `COLORS` order. */
export interface CityState {
	cubes: [number, number, number, number];
	station: boolean;
}

export interface PendingRequest {
	requester: PlayerId;
	responder: PlayerId;
	action: PlayerAction;
}

export interface PlayerSummary {
	role: Role;
	location: CityId;
	/** Hands are public: every viewer, spectators included, sees every card. */
	hand: PlayerCard[];
	hand_size: number;
	stored_event: EventKind | null;
	/** Roles this seat marked under the role-choice house rule (empty: any). Absent without the rule. */
	role_preferences?: Role[];
}

export interface EventOffer {
	event: EventKind;
	source: EventSource;
}

export interface PlayerView {
	/** `null` for spectators. */
	viewer: PlayerId | null;
	difficulty: Difficulty;
	cities: CityState[];
	supply: [number, number, number, number];
	cures: [CureStatus, CureStatus, CureStatus, CureStatus];
	outbreaks: number;
	infection_rate_index: number;
	infection_rate: number;
	infection_deck_size: number;
	infection_discard: CityId[];
	infection_removed: CityId[];
	player_deck_size: number;
	player_discard: PlayerCard[];
	events_removed: EventKind[];
	epidemics_total: number;
	epidemics_drawn: number;
	players: PlayerSummary[];
	first_player: PlayerId;
	first_player_random: boolean;
	turn: PlayerId;
	turn_number: number;
	actions_left: number;
	skip_infect: boolean;
	waiting: Waiting;
	pending: PendingRequest | null;
	/** The revealed Forecast cards, top first; only for the player rearranging them. */
	forecast: CityId[] | null;
	outcome: Outcome | null;
	plan: PlanView;
	/** All four cures are found but the win is only final once the active player ends the turn. */
	victory_pending: boolean;
	legal: PlayerAction[];
	event_offers: EventOffer[];
}

/** One entry of `map_json()`. */
export interface MapCity {
	id: CityId;
	name: string;
	color: Color;
	country: string;
	population: number;
	density: number;
	lat: number;
	lon: number;
	adjacent: CityId[];
}

export interface GameConfig {
	players: number;
	difficulty: Difficulty;
	/** Decimal string: u64 does not fit a JS number. */
	seed: string;
	roles?: Role[] | null;
	/** Role-choice house rule: the roles each seat would accept (empty: any). */
	role_preferences?: Role[][] | null;
}

export const MAX_STATIONS = 6;
export const HAND_LIMIT = 7;
export const MAX_OUTBREAKS = 8;
export const CUBES_PER_COLOR = 24;
export const INFECTION_RATES = [2, 2, 2, 3, 3, 4, 4] as const;
