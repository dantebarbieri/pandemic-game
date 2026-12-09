// Structural checks for views the lab builds or edits. A scene that breaks the rules of the game
// (for example more than 24 cubes of a colour) would make the UI look wrong in ways real play
// never produces, so tests run every scene through this.

import {
	COLORS,
	CUBES_PER_COLOR,
	INFECTION_RATES,
	MAX_OUTBREAKS,
	MAX_STATIONS,
	type GameEvent,
	type PlayerView
} from '#lib/play/types.ts';

const CITY_COUNT = 48;

/** Returns a list of human-readable problems; empty means the view is consistent. */
export function validateView(view: PlayerView): string[] {
	const bad: string[] = [];
	const check = (ok: boolean, message: string) => {
		if (!ok) bad.push(message);
	};

	check(view.cities.length === CITY_COUNT, `expected ${CITY_COUNT} cities, got ${view.cities.length}`);
	view.cities.forEach((c, id) => {
		check(
			c.cubes.every((n) => Number.isInteger(n) && n >= 0 && n <= 3),
			`city ${id} has cubes outside 0..3: ${c.cubes.join(',')}`
		);
	});
	COLORS.forEach((color, i) => {
		const onMap = view.cities.reduce((n, c) => n + c.cubes[i], 0);
		check(view.supply[i] >= 0, `${color} supply is negative`);
		check(
			view.supply[i] + onMap === CUBES_PER_COLOR,
			`${color}: supply ${view.supply[i]} + map ${onMap} != ${CUBES_PER_COLOR}`
		);
	});
	check(view.cities.filter((c) => c.station).length <= MAX_STATIONS, 'more than six stations');

	check(view.outbreaks >= 0 && view.outbreaks <= MAX_OUTBREAKS, `outbreaks ${view.outbreaks} out of range`);
	check(
		view.infection_rate === INFECTION_RATES[view.infection_rate_index],
		`infection rate ${view.infection_rate} does not match index ${view.infection_rate_index}`
	);
	check(
		view.infection_deck_size + view.infection_discard.length + view.infection_removed.length === CITY_COUNT,
		'infection deck, discard and removed cards do not add up to 48'
	);
	check(
		new Set([...view.infection_discard, ...view.infection_removed]).size ===
			view.infection_discard.length + view.infection_removed.length,
		'a city appears twice among infection discards'
	);
	check(view.player_deck_size >= 0, 'player deck size is negative');
	check(view.epidemics_drawn <= view.epidemics_total, 'more epidemics drawn than in the deck');

	check(view.players.length >= 2 && view.players.length <= 6, `${view.players.length} players`);
	view.players.forEach((p, i) => {
		check(p.location >= 0 && p.location < CITY_COUNT, `player ${i} is in an unknown city`);
		if (p.hand) check(p.hand.length === p.hand_size, `player ${i}: hand_size ${p.hand_size} != ${p.hand.length}`);
	});
	check(view.turn >= 0 && view.turn < view.players.length, 'turn seat out of range');
	check(
		view.viewer === null || (view.viewer >= 0 && view.viewer < view.players.length),
		'viewer seat out of range'
	);

	const cityCards = new Set<number>();
	const countCard = (card: { type: string; value?: unknown }, where: string) => {
		if (card.type !== 'City') return;
		const id = card.value as number;
		check(!cityCards.has(id), `city card ${id} appears twice (${where})`);
		cityCards.add(id);
	};
	view.players.forEach((p, i) => p.hand?.forEach((c) => countCard(c, `hand ${i}`)));
	view.player_discard.forEach((c) => countCard(c, 'discard'));

	if (view.outcome === null) {
		check(view.waiting.type !== 'Finished', 'finished waiting without an outcome');
	} else {
		check(view.waiting.type === 'Finished', 'outcome set but the game is still waiting');
		check(view.legal.length === 0, 'finished game still lists legal actions');
		check(view.event_offers.length === 0, 'finished game still offers events');
		check(view.actions_left === 0, 'finished game still has actions left');
	}
	return bad;
}

/** Every city id mentioned by the events must exist. */
export function validateEvents(events: readonly GameEvent[]): string[] {
	const bad: string[] = [];
	const known = (id: number) => Number.isInteger(id) && id >= 0 && id < CITY_COUNT;
	for (const e of events) {
		if ('city' in e && !known(e.city)) bad.push(`${e.type}: unknown city ${e.city}`);
		if (e.type === 'CureDiscovered' && !e.cards.every(known)) bad.push('CureDiscovered: unknown card');
	}
	return bad;
}
