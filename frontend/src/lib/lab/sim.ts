// Deterministic helpers that drive the real WASM engine (a seeded bot) and tweak copies of its
// views (cubes, cures, outbreak chains). Plain TypeScript so vitest can exercise it under Node.

import { groupLegal } from '#lib/game/actions.ts';
import { appendBatch, type LogBatch } from '#lib/game/log.ts';
import { awaitedSeat } from '#lib/play/seating.ts';
import {
	COLORS,
	INFECTION_RATES,
	type CityId,
	type Color,
	type GameEvent,
	type LossReason,
	type MapCity,
	type PlayerAction,
	type PlayerCard,
	type PlayerView
} from '#lib/play/types.ts';
import type { LocalEngine } from '#lib/wasm.ts';

export type Rng = () => number;

/** Small seeded PRNG so every scene is identical on every run. */
export function mulberry32(seed: number): Rng {
	let a = seed >>> 0;
	return () => {
		a = (a + 0x6d2b79f5) >>> 0;
		let t = a;
		t = Math.imul(t ^ (t >>> 15), t | 1);
		t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
	};
}

export interface BotStyle {
	/** Chance of treating when a treat is legal. */
	treat: number;
	/** Build a station whenever possible while fewer than this many exist. */
	maxStations: number;
	/** Walk towards cities whose card is in hand (so stations can be built there). */
	seekCards: boolean;
}

/** Pick a legal action for the seat the engine is waiting for. */
export function pickAction(view: PlayerView, style: BotStyle, rng: Rng): PlayerAction {
	const g = groupLegal(view.legal);
	if (g.discards.length > 0) return g.discards.find((d) => d.card.type === 'City') ?? g.discards[0];
	if (g.forecastOrder) return g.forecastOrder;
	if (g.canPassWindow) return { type: 'PassWindow' };
	if (g.canApprove) return { type: 'Approve' };
	if (view.waiting.type === 'Actions' && view.actions_left > 0) {
		const stations = view.cities.filter((c) => c.station).length;
		const build = g.builds.find((b) => b.remove_from === null);
		if (build && stations < style.maxStations) return build;
		if (g.treats.length > 0 && rng() < style.treat) return g.treats[0];
		const drives = g.moves.filter((m) => m.target === view.turn && m.mv.type === 'Drive');
		if (drives.length > 0) {
			if (style.seekCards) {
				const held = new Set<CityId>();
				for (const card of view.players[view.turn].hand ?? []) {
					if (card.type === 'City') held.add(card.value);
				}
				const wanted = drives.filter((m) => held.has(m.mv.to) && !view.cities[m.mv.to].station);
				if (wanted.length > 0) return wanted[Math.floor(rng() * wanted.length)];
			}
			return drives[Math.floor(rng() * drives.length)];
		}
	}
	return { type: 'EndActions' };
}

export interface BotRun {
	/** Log batches including everything played so far. */
	batches: LogBatch[];
	/** Seat the engine is waiting for, or `null` when the game is over. */
	seat: number | null;
	/** That seat's view, or `null` when the game is over. */
	view: PlayerView | null;
	/** True when `stop` accepted a state; false when the step limit or the game end came first. */
	stopped: boolean;
}

export interface BotOptions {
	style: BotStyle;
	rng: Rng;
	batches: LogBatch[];
	/** Called with the awaited seat's view before each action. */
	stop: (view: PlayerView, seat: number) => boolean;
	maxSteps?: number;
}

export function nextBatchId(batches: readonly LogBatch[]): number {
	return (batches.at(-1)?.id ?? 0) + 1;
}

export function runBot(engine: LocalEngine, opts: BotOptions): BotRun {
	let batches = opts.batches;
	const limit = opts.maxSteps ?? 600;
	for (let step = 0; step <= limit; step++) {
		const seat = awaitedSeat(engine.view(null).waiting);
		if (seat === null) return { batches, seat: null, view: null, stopped: false };
		const view = engine.view(seat);
		if (opts.stop(view, seat)) return { batches, seat, view, stopped: true };
		if (step === limit) break;
		let reply = engine.apply(seat, pickAction(view, opts.style, opts.rng), null);
		if (!reply.ok) {
			reply = engine.apply(seat, { type: 'EndActions' }, null);
			if (!reply.ok) throw new Error(`bot is stuck: ${reply.error.message}`);
		}
		batches = appendBatch(batches, { id: nextBatchId(batches), actor: seat, events: reply.events });
	}
	return { batches, seat: null, view: null, stopped: false };
}

// ----- Edits to a copy of a view ---------------------------------------------------------

export function cloneView(view: PlayerView): PlayerView {
	return structuredClone(view);
}

export function cityIdByName(map: readonly MapCity[], name: string): CityId {
	const found = map.find((c) => c.name === name);
	if (!found) throw new Error(`unknown city: ${name}`);
	return found.id;
}

export function colorIndex(color: Color): number {
	return COLORS.indexOf(color);
}

export function totalCubes(view: PlayerView, color: Color): number {
	const ci = colorIndex(color);
	return view.cities.reduce((n, c) => n + c.cubes[ci], 0);
}

/** Set one city's cubes of a colour; the supply is adjusted so the 24-cube budget stays true. */
export function setCubes(view: PlayerView, city: CityId, color: Color, count: number) {
	const ci = colorIndex(color);
	const have = view.cities[city].cubes[ci];
	if (view.supply[ci] + have - count < 0) throw new Error(`not enough ${color} cubes in supply`);
	view.supply[ci] += have - count;
	view.cities[city].cubes[ci] = count;
}

export function clearColor(view: PlayerView, color: Color) {
	for (let i = 0; i < view.cities.length; i++) setCubes(view, i, color, 0);
}

/** Put `total` cubes of a colour on the map (three per city, cities of that colour first). */
export function fillColor(view: PlayerView, map: readonly MapCity[], color: Color, total: number) {
	clearColor(view, color);
	const order = [...map.filter((c) => c.color === color), ...map.filter((c) => c.color !== color)];
	let left = total;
	for (const city of order) {
		if (left <= 0) break;
		const n = Math.min(3, left);
		setCubes(view, city.id, color, n);
		left -= n;
	}
}

/** Make sure a city is still in the infection deck (not in the discard pile). */
export function returnToInfectionDeck(view: PlayerView, city: CityId) {
	const i = view.infection_discard.indexOf(city);
	if (i < 0) return;
	view.infection_discard.splice(i, 1);
	view.infection_deck_size += 1;
}

/** Remove a city card from every hand and the discard pile, and return it for reuse. */
export function claimCityCard(view: PlayerView, city: CityId): PlayerCard {
	for (const p of view.players) {
		if (!p.hand) continue;
		const i = p.hand.findIndex((c) => c.type === 'City' && c.value === city);
		if (i >= 0) {
			p.hand.splice(i, 1);
			p.hand_size = p.hand.length;
		}
	}
	view.player_discard = view.player_discard.filter((c) => !(c.type === 'City' && c.value === city));
	return { type: 'City', value: city };
}

export function setHand(view: PlayerView, seat: number, cards: PlayerCard[]) {
	const p = view.players[seat];
	p.hand = cards;
	p.hand_size = cards.length;
}

/** Give a seat `count` cards of one colour (plus up to two cards it already held). */
export function giveCureHand(
	view: PlayerView,
	map: readonly MapCity[],
	seat: number,
	color: Color,
	count = 5
): CityId[] {
	const rest = (view.players[seat].hand ?? []).filter(
		(c) => !(c.type === 'City' && map[c.value].color === color)
	);
	const cards = map.filter((c) => c.color === color).slice(0, count);
	const claimed = cards.map((c) => claimCityCard(view, c.id));
	setHand(view, seat, [...claimed, ...rest.slice(0, 2)]);
	return cards.map((c) => c.id);
}

/** Spend the given city cards from a hand and put them in the player discard pile. */
export function discardCityCards(view: PlayerView, seat: number, cities: readonly CityId[]) {
	const p = view.players[seat];
	const gone = new Set(cities);
	p.hand = (p.hand ?? []).filter((c) => !(c.type === 'City' && gone.has(c.value)));
	p.hand_size = p.hand.length;
	for (const value of cities) view.player_discard.push({ type: 'City', value });
}

// ----- Infection steps, mirroring the rules of the real engine ---------------------------

export interface Draft {
	view: PlayerView;
	map: readonly MapCity[];
	events: GameEvent[];
}

export function loseGame(d: Draft, reason: LossReason) {
	const v = d.view;
	v.outcome = { Lost: { reason } };
	v.waiting = { type: 'Finished', outcome: v.outcome };
	v.actions_left = 0;
	v.legal = [];
	v.event_offers = [];
	d.events.push({ type: 'Lost', reason });
}

export function winGame(d: Draft) {
	const v = d.view;
	v.outcome = 'Won';
	v.waiting = { type: 'Finished', outcome: 'Won' };
	v.actions_left = 0;
	v.legal = [];
	v.event_offers = [];
	d.events.push({ type: 'Won' });
}

export function placeCube(d: Draft, city: CityId, color: Color, chain: CityId[]) {
	const v = d.view;
	if (v.outcome) return;
	const ci = colorIndex(color);
	if (v.cities[city].cubes[ci] >= 3) {
		outbreak(d, city, color, chain);
		return;
	}
	if (v.supply[ci] === 0) {
		loseGame(d, { CubesExhausted: { color } });
		return;
	}
	v.supply[ci] -= 1;
	v.cities[city].cubes[ci] += 1;
	d.events.push({ type: 'CubePlaced', city, color });
}

export function outbreak(d: Draft, city: CityId, color: Color, chain: CityId[]) {
	const v = d.view;
	if (chain.includes(city)) return;
	chain.push(city);
	v.outbreaks += 1;
	d.events.push({ type: 'Outbreak', city, color });
	if (v.outbreaks >= 8) {
		loseGame(d, 'OutbreaksReached8');
		return;
	}
	for (const neighbour of d.map[city].adjacent) {
		placeCube(d, neighbour, color, chain);
		if (v.outcome) return;
	}
}

/** Draw an infection card from the top and infect that city (one normal infection step). */
export function infectFromDeck(d: Draft, city: CityId) {
	const v = d.view;
	returnToInfectionDeck(v, city);
	v.infection_deck_size -= 1;
	v.infection_discard.push(city);
	d.events.push({ type: 'InfectionCardDrawn', city });
	placeCube(d, city, d.map[city].color, []);
}

/** An epidemic: raise the rate, infect the bottom card with three cubes, then intensify. */
export function epidemic(d: Draft, player: number, city: CityId) {
	const v = d.view;
	const color = d.map[city].color;
	returnToInfectionDeck(v, city);
	v.epidemics_drawn += 1;
	v.player_deck_size -= 1;
	d.events.push({ type: 'EpidemicDrawn', player });
	v.infection_rate_index += 1;
	v.infection_rate = INFECTION_RATES[v.infection_rate_index];
	d.events.push({ type: 'EpidemicIncrease', infection_rate: v.infection_rate });
	v.infection_deck_size -= 1;
	v.infection_discard.push(city);
	d.events.push({ type: 'EpidemicInfect', city });
	const chain: CityId[] = [];
	for (let i = 0; i < 3 && !v.outcome; i++) placeCube(d, city, color, chain);
	if (v.outcome) return;
	v.infection_deck_size += v.infection_discard.length;
	v.infection_discard = [];
	d.events.push({ type: 'EpidemicIntensify' });
}
