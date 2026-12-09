// Reproducible game states for the hidden /lab route. Real engine views are reached by playing
// legal actions with a seeded bot; the event-driven scenes then edit a copy of one such view and
// pair it with a hand-written event batch, so animations can be replayed on demand.

import { appendBatch, type LogBatch } from '#lib/game/log.ts';
import { awaitedSeat } from '#lib/play/seating.ts';
import {
	LocalEngine,
	loadMap,
	type WasmApi
} from '#lib/wasm.ts';
import type {
	CityId,
	GameConfig,
	GameEvent,
	MapCity,
	PlayerAction,
	PlayerView
} from '#lib/play/types.ts';
import { HAND_LIMIT } from '#lib/play/types.ts';
import {
	cityIdByName,
	clearColor,
	cloneView,
	discardCityCards,
	epidemic,
	fillColor,
	giveCureHand,
	infectFromDeck,
	loseGame,
	mulberry32,
	nextBatchId,
	runBot,
	setCubes,
	winGame,
	type BotStyle,
	type Draft
} from './sim.ts';

export const SCENE_NAMES = [
	'lobby',
	'local-setup',
	'board',
	'hand',
	'discard',
	'outbreak',
	'epidemic',
	'cure',
	'eradicated',
	'won',
	'lost-outbreaks',
	'lost-cubes',
	'lost-deck',
	'planning',
	'forecast-barrier',
	'victory-pending'
] as const;
export type SceneName = (typeof SCENE_NAMES)[number];

export function isSceneName(value: string | null | undefined): value is SceneName {
	return SCENE_NAMES.includes(value as SceneName);
}

export const SCENE_INFO: Record<SceneName, { title: string; description: string }> = {
	lobby: { title: 'Room lobby', description: 'The online room lobby with a few seats taken.' },
	'local-setup': { title: 'Local setup', description: 'Pass-and-play settings screen.' },
	board: {
		title: 'Mid-game board',
		description: 'Four players, spread-out pawns, stations and cubes. Real engine, playable.'
	},
	hand: {
		title: 'Full hand',
		description: 'Seven cards including an event card; the next draw forces a discard. Playable.'
	},
	discard: {
		title: 'Discard prompt',
		description: 'The engine is waiting for a hand-size discard (eight cards). Playable.'
	},
	outbreak: { title: 'Outbreak chain', description: 'An outbreak that spreads and triggers another.' },
	epidemic: { title: 'Epidemic', description: 'Epidemic drawn, rate raised, city hit, discard shuffled back.' },
	cure: { title: 'Cure discovered', description: 'Blue cure found while Yellow is already cured.' },
	eradicated: { title: 'Eradicated', description: 'The last Yellow cube is treated away.' },
	won: { title: 'Victory', description: 'The fourth cure is found.' },
	'lost-outbreaks': { title: 'Defeat: outbreaks', description: 'The eighth outbreak.' },
	'lost-cubes': { title: 'Defeat: cubes', description: 'No Red cubes left to place.' },
	'lost-deck': { title: 'Defeat: deck', description: 'The player deck cannot be drawn from.' },
	planning: {
		title: 'Planning with undo history',
		description: 'Two drives planned: Undo, Reset and End turn are available. Real engine, playable.'
	},
	'forecast-barrier': {
		title: 'Forecast barrier',
		description: 'A Forecast was played, then a drive: earlier steps are locked. Real engine, playable.'
	},
	'victory-pending': {
		title: 'Victory pending',
		description: 'All four cures found; Claim victory ends the game, Undo takes the cure back. Scripted.'
	}
};

export interface GameScene {
	kind: 'game';
	name: SceneName;
	names: string[];
	/** State before `events` arrive (shown first on autoplay and replay). */
	before: PlayerView;
	/** State after `events`; also what a scene shows when it is not autoplayed. */
	after: PlayerView;
	/** Batch delivered on autoplay and replay. Empty for scenes that are plain engine play. */
	events: GameEvent[];
	/** Log batches that precede `events`. */
	history: LogBatch[];
	/** Seat the on-screen player is, i.e. the viewer of both views. */
	seat: number;
	/** Live engine for scenes that are pure play: actions can be applied for real. */
	engine: LocalEngine | null;
	/** Scripted answers for scenes without an engine: the next view (and events) per action type. */
	script: Partial<Record<PlayerAction['type'], { view: PlayerView; events: GameEvent[] }>> | null;
}

export interface PageScene {
	kind: 'lobby' | 'local-setup';
	name: SceneName;
}

export type Scene = GameScene | PageScene;

// ----- Real play -------------------------------------------------------------------------

interface Played {
	engine: LocalEngine;
	seat: number;
	view: PlayerView;
	batches: LogBatch[];
}

const NAMES = ['Ada', 'Ben', 'Chen', 'Dara'];

export const BOARD_SEED = '38';
export const HAND_SEED = '1';
export const DISCARD_SEED = '1';

const BOARD_STYLE: BotStyle = { treat: 0.25, maxStations: 4, seekCards: true };
const CARD_HOARDER: BotStyle = { treat: 0.3, maxStations: 0, seekCards: false };

function start(wasm: WasmApi, config: GameConfig): { engine: LocalEngine; batches: LogBatch[] } {
	const engine = LocalEngine.create(wasm, config);
	return { engine, batches: [{ id: 1, actor: null, events: engine.startEvents(null) }] };
}

function finishPlay(engine: LocalEngine, run: ReturnType<typeof runBot>, what: string): Played {
	if (!run.stopped || run.seat === null || run.view === null) {
		engine.dispose();
		throw new Error(`scene "${what}": the seeded bot did not reach the wanted state`);
	}
	return { engine, seat: run.seat, view: run.view, batches: run.batches };
}

export function stationCount(view: PlayerView): number {
	return view.cities.filter((c) => c.station).length;
}

export function cubesOnMap(view: PlayerView): number {
	return view.cities.reduce((n, c) => n + c.cubes.reduce((a, b) => a + b, 0), 0);
}

export function hasEventCard(view: PlayerView, seat: number): boolean {
	return (view.players[seat].hand ?? []).some((c) => c.type === 'Event');
}

/** Four players, open hands, a few rounds in. */
export function playBoard(wasm: WasmApi, seed = BOARD_SEED): Played {
	const { engine, batches } = start(wasm, {
		players: 4,
		difficulty: 'Standard',
		seed,
		open_hands: true,
		roles: ['Dispatcher', 'Medic', 'Researcher', 'OperationsExpert']
	});
	const map = loadMap(wasm);
	const run = runBot(engine, {
		style: BOARD_STYLE,
		rng: mulberry32(Number(seed)),
		batches,
		stop: (v) =>
			v.waiting.type === 'Actions' &&
			v.actions_left === 4 &&
			v.turn_number >= 13 &&
			v.outcome === null &&
			stationCount(v) >= 4 &&
			new Set(v.players.map((p) => p.location)).size === 4 &&
			v.cities.filter((c) => c.cubes.some((n) => n > 0)).length >= 12 &&
			v.cities.some((c) => c.cubes.some((n) => n >= 2)) &&
			map.length === 48
	});
	return finishPlay(engine, run, 'board');
}

/** Three players, private hands: nobody spends cards, so the viewer ends up holding seven. */
export function playHand(wasm: WasmApi, seed = HAND_SEED): Played {
	const { engine, batches } = start(wasm, {
		players: 3,
		difficulty: 'Standard',
		seed,
		open_hands: false
	});
	const run = runBot(engine, {
		style: CARD_HOARDER,
		rng: mulberry32(Number(seed)),
		batches,
		stop: (v, seat) =>
			v.waiting.type === 'Actions' &&
			v.actions_left === 4 &&
			(v.players[seat].hand?.length ?? 0) === HAND_LIMIT &&
			hasEventCard(v, seat)
	});
	return finishPlay(engine, run, 'hand');
}

/** Two players, private hands: the engine asks the viewer to discard down to seven. */
export function playDiscard(wasm: WasmApi, seed = DISCARD_SEED): Played {
	const { engine, batches } = start(wasm, {
		players: 2,
		difficulty: 'Standard',
		seed,
		open_hands: false
	});
	const run = runBot(engine, {
		style: CARD_HOARDER,
		rng: mulberry32(Number(seed)),
		batches,
		stop: (v, seat) =>
			v.waiting.type === 'Discard' &&
			(v.players[seat].hand?.length ?? 0) === HAND_LIMIT + 1 &&
			hasEventCard(v, seat)
	});
	return finishPlay(engine, run, 'discard');
}

function liveScene(name: SceneName, played: Played, names: string[]): GameScene {
	return {
		kind: 'game',
		name,
		names,
		before: played.view,
		after: played.view,
		events: [],
		history: played.batches,
		seat: played.seat,
		engine: played.engine,
		script: null
	};
}

// ----- Turn planning ---------------------------------------------------------------------

function seatOfEngine(engine: LocalEngine): number {
	const seat = awaitedSeat(engine.view(null).waiting);
	if (seat === null) throw new Error('the scene game is already over');
	return seat;
}

function step(engine: LocalEngine, batches: LogBatch[], action: PlayerAction): LogBatch[] {
	const seat = seatOfEngine(engine);
	const reply = engine.apply(seat, action, null);
	if (!reply.ok) throw new Error(`scene step failed: ${reply.error.message}`);
	return appendBatch(batches, { id: nextBatchId(batches), actor: seat, events: reply.events });
}

function firstDrive(engine: LocalEngine): PlayerAction {
	const seat = seatOfEngine(engine);
	const drive = engine
		.view(seat)
		.legal.find((a) => a.type === 'Move' && a.target === seat && a.mv.type === 'Drive');
	if (!drive) throw new Error('scene: no drive available');
	return drive;
}

export const PLANNING_SEED = '5';

/** Two players, open hands: two drives are planned, so Undo and Reset both have history. */
export function playPlanning(wasm: WasmApi, seed = PLANNING_SEED): Played {
	const { engine, batches: first } = start(wasm, { players: 2, difficulty: 'Introductory', seed, open_hands: true });
	let batches = first;
	for (let i = 0; i < 2; i++) batches = step(engine, batches, firstDrive(engine));
	const seat = seatOfEngine(engine);
	return { engine, seat, view: engine.view(seat), batches };
}

/** The first seed (searching upwards) whose active player starts the turn holding Forecast. */
export function playForecastBarrier(wasm: WasmApi): Played {
	for (let n = 1; n <= 400; n++) {
		const { engine, batches: first } = start(wasm, {
			players: 2,
			difficulty: 'Introductory',
			seed: String(n),
			open_hands: true
		});
		const seat = seatOfEngine(engine);
		const offer = engine.view(seat).event_offers.find((o) => o.event === 'Forecast');
		if (!offer) {
			engine.dispose();
			continue;
		}
		let batches = step(engine, first, { type: 'PlayEvent', play: { type: 'Forecast' }, source: offer.source });
		const order = engine.view(seat).legal.find((a) => a.type === 'ForecastOrder');
		if (!order) throw new Error('scene: Forecast did not ask for an order');
		batches = step(engine, batches, order);
		batches = step(engine, batches, firstDrive(engine));
		return { engine, seat, view: engine.view(seat), batches };
	}
	throw new Error('scene "forecast-barrier": no seed with Forecast in the opening hand');
}

/** All four cures found, win not claimed yet. Scripted: Undo and Claim victory move between views. */
function victoryPending(wasm: WasmApi, map: readonly MapCity[]): GameScene {
	const base = playBoard(wasm);
	try {
		const seat = base.seat;
		const undone = cloneView(base.view);
		undone.cities[undone.players[seat].location].station = true;
		undone.cures = ['Cured', 'Cured', 'Cured', 'Uncured'];
		undone.outbreaks = Math.min(undone.outbreaks, 3);
		const cards = giveCureHand(undone, map, seat, 'Red');
		undone.victory_pending = false;
		undone.plan = { undoable: 0, barrier: null, next_undo: null };
		undone.legal = [{ type: 'EndActions' }];

		const pending = cloneView(undone);
		discardCityCards(pending, seat, cards);
		pending.cures = ['Cured', 'Cured', 'Cured', 'Cured'];
		pending.actions_left = 3;
		pending.victory_pending = true;
		const cure: PlayerAction = { type: 'DiscoverCure', color: 'Red', cards };
		pending.plan = { undoable: 1, barrier: null, next_undo: { actor: seat, action: cure } };
		pending.legal = [{ type: 'Undo' }, { type: 'Reset' }, { type: 'EndActions' }];

		const won = draft(pending, map);
		winGame(won);
		won.view.plan = { undoable: 0, barrier: null, next_undo: null };
		return {
			kind: 'game',
			name: 'victory-pending',
			names: NAMES,
			before: pending,
			after: pending,
			events: [],
			history: base.batches,
			seat,
			engine: null,
			script: {
				Undo: { view: undone, events: [{ type: 'PlanUndone', by: seat, actor: seat, action: cure }] },
				EndActions: { view: won.view, events: won.events }
			}
		};
	} finally {
		base.engine.dispose();
	}
}

// ----- Event-driven scenes: edited copies of the board view ------------------------------

interface Edit {
	before: PlayerView;
	after: PlayerView;
	events: GameEvent[];
}

function draft(before: PlayerView, map: readonly MapCity[], events: GameEvent[] = []): Draft {
	return { view: cloneView(before), map, events };
}

function seatOf(view: PlayerView): number {
	if (view.viewer === null) throw new Error('scene base has no viewer');
	return view.viewer;
}

/** Spend an action the way the engine does: it joins the turn plan, so Undo and Reset are offered. */
function useAction(view: PlayerView, actor: number, action: PlayerAction) {
	view.actions_left = Math.max(0, view.actions_left - 1);
	view.plan = { ...view.plan, undoable: view.plan.undoable + 1, next_undo: { actor, action } };
	view.legal = [
		...view.legal.filter((a) => a.type !== 'Undo' && a.type !== 'Reset'),
		{ type: 'Undo' },
		{ type: 'Reset' }
	];
}

function editOutbreak(base: PlayerView, map: readonly MapCity[]): Edit {
	const before = cloneView(base);
	const id = (name: string) => cityIdByName(map, name);
	before.outbreaks = 4;
	clearColor(before, 'Blue');
	setCubes(before, id('Paris'), 'Blue', 3);
	setCubes(before, id('Essen'), 'Blue', 3);
	setCubes(before, id('London'), 'Blue', 1);
	setCubes(before, id('Madrid'), 'Blue', 2);
	setCubes(before, id('Milan'), 'Blue', 1);
	setCubes(before, id('Chicago'), 'Blue', 2);
	setCubes(before, id('Atlanta'), 'Blue', 1);
	const d = draft(before, map);
	infectFromDeck(d, id('Paris'));
	infectFromDeck(d, id('Manila'));
	return { before, after: d.view, events: d.events };
}

function editEpidemic(base: PlayerView, map: readonly MapCity[]): Edit {
	const before = cloneView(base);
	const id = (name: string) => cityIdByName(map, name);
	before.epidemics_drawn = 2;
	before.infection_rate_index = 2;
	before.infection_rate = 2;
	setCubes(before, id('Lagos'), 'Yellow', 0);
	const d = draft(before, map);
	epidemic(d, seatOf(before), id('Lagos'));
	for (const name of ['Jakarta', 'Moscow', 'Seoul']) infectFromDeck(d, id(name));
	return { before, after: d.view, events: d.events };
}

function editCure(base: PlayerView, map: readonly MapCity[]): Edit {
	const before = cloneView(base);
	const seat = seatOf(before);
	before.cities[before.players[seat].location].station = true;
	before.cures = ['Uncured', 'Cured', 'Uncured', 'Uncured'];
	const cards = giveCureHand(before, map, seat, 'Blue');
	const d = draft(before, map, [{ type: 'CureDiscovered', player: seat, color: 'Blue', cards }]);
	discardCityCards(d.view, seat, cards);
	d.view.cures = ['Cured', 'Cured', 'Uncured', 'Uncured'];
	useAction(d.view, seat, { type: 'DiscoverCure', color: 'Blue', cards });
	return { before, after: d.view, events: d.events };
}

function editEradicated(base: PlayerView, map: readonly MapCity[]): Edit {
	const before = cloneView(base);
	const seat = seatOf(before);
	const city = before.players[seat].location;
	before.cures = ['Cured', 'Cured', 'Uncured', 'Uncured'];
	clearColor(before, 'Yellow');
	setCubes(before, city, 'Yellow', 1);
	const d = draft(before, map, [
		{ type: 'Treated', player: seat, city, color: 'Yellow', removed: 1 },
		{ type: 'Eradicated', color: 'Yellow' }
	]);
	setCubes(d.view, city, 'Yellow', 0);
	d.view.cures = ['Cured', 'Eradicated', 'Uncured', 'Uncured'];
	useAction(d.view, seat, { type: 'Treat', color: 'Yellow' });
	return { before, after: d.view, events: d.events };
}

function editWon(base: PlayerView, map: readonly MapCity[]): Edit {
	const before = cloneView(base);
	const seat = seatOf(before);
	before.cities[before.players[seat].location].station = true;
	before.cures = ['Cured', 'Cured', 'Cured', 'Uncured'];
	before.outbreaks = Math.min(before.outbreaks, 3);
	const cards = giveCureHand(before, map, seat, 'Red');
	const d = draft(before, map, [{ type: 'CureDiscovered', player: seat, color: 'Red', cards }]);
	discardCityCards(d.view, seat, cards);
	d.view.cures = ['Cured', 'Cured', 'Cured', 'Cured'];
	winGame(d);
	return { before, after: d.view, events: d.events };
}

function editLostOutbreaks(base: PlayerView, map: readonly MapCity[]): Edit {
	const before = cloneView(base);
	const id = (name: string) => cityIdByName(map, name);
	before.outbreaks = 6;
	clearColor(before, 'Black');
	setCubes(before, id('Istanbul'), 'Black', 3);
	setCubes(before, id('Baghdad'), 'Black', 3);
	setCubes(before, id('Cairo'), 'Black', 2);
	setCubes(before, id('Moscow'), 'Black', 1);
	const d = draft(before, map);
	infectFromDeck(d, id('Istanbul'));
	return { before, after: d.view, events: d.events };
}

function editLostCubes(base: PlayerView, map: readonly MapCity[]): Edit {
	const before = cloneView(base);
	fillColor(before, map, 'Red', 23);
	const red = map.filter((c) => c.color === 'Red');
	const d = draft(before, map);
	infectFromDeck(d, red[7].id);
	infectFromDeck(d, red[8].id);
	return { before, after: d.view, events: d.events };
}

function editLostDeck(base: PlayerView, map: readonly MapCity[]): Edit {
	const before = cloneView(base);
	before.player_deck_size = 1;
	const d = draft(before, map);
	loseGame(d, 'PlayerDeckExhausted');
	return { before, after: d.view, events: d.events };
}

const EDITS: Partial<Record<SceneName, (base: PlayerView, map: readonly MapCity[]) => Edit>> = {
	outbreak: editOutbreak,
	epidemic: editEpidemic,
	cure: editCure,
	eradicated: editEradicated,
	won: editWon,
	'lost-outbreaks': editLostOutbreaks,
	'lost-cubes': editLostCubes,
	'lost-deck': editLostDeck
};

/** Scenes whose events can be replayed (everything built from an edited view). */
export const EVENT_SCENES = Object.keys(EDITS) as SceneName[];

/** Build a scene. The WASM module must already be loaded. */
export function buildScene(name: SceneName, wasm: WasmApi): Scene {
	if (name === 'lobby' || name === 'local-setup') return { kind: name, name };
	const map = loadMap(wasm);
	if (name === 'board') return liveScene(name, playBoard(wasm), NAMES);
	if (name === 'hand') return liveScene(name, playHand(wasm), NAMES.slice(0, 3));
	if (name === 'discard') return liveScene(name, playDiscard(wasm), NAMES.slice(0, 2));
	if (name === 'planning') return liveScene(name, playPlanning(wasm), NAMES.slice(0, 2));
	if (name === 'forecast-barrier') return liveScene(name, playForecastBarrier(wasm), NAMES.slice(0, 2));
	if (name === 'victory-pending') return victoryPending(wasm, map);
	const edit = EDITS[name];
	if (!edit) throw new Error(`unknown scene: ${name}`);
	const base = playBoard(wasm);
	try {
		const result = edit(base.view, map);
		return {
			kind: 'game',
			name,
			names: NAMES,
			before: result.before,
			after: result.after,
			events: result.events,
			history: base.batches,
			seat: base.seat,
			engine: null,
			script: null
		};
	} finally {
		base.engine.dispose();
	}
}

/** The log batch a scene's events form, appended after its history. */
export function sceneBatch(scene: GameScene): LogBatch {
	return { id: nextBatchId(scene.history), actor: scene.seat, events: scene.events };
}

export type { CityId };
