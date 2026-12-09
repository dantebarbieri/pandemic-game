// Turns the events of one batch into timed effect cues. Pure: no DOM, no clock, no Svelte.
// The game state a batch produced is already final in the view, so a few things (which pile slot
// a cube lands in, what the outbreak counter reads after each outbreak) are recovered by walking
// the batch backwards from that final view.

import { diseaseName, eventName, lossText } from '#lib/game/info.ts';
import type { Point } from '#lib/game/map.ts';
import type { CityId, Color, GameEvent, MapCity, PlayerView } from '#lib/play/types.ts';
import { COLORS } from '#lib/play/types.ts';
import type { BannerCue, Cue, CueInit, Timeline } from './types';

export interface TimelineContext {
	cities: readonly MapCity[];
	/** The view after the batch. */
	view: PlayerView;
	/** Projected city positions, used to size pawn glides. */
	points: readonly Point[];
}

export interface TimelineOptions {
	reduced: boolean;
}

/** Durations and gaps in ms before compression. */
export const TIMING = {
	glideWalk: 420,
	glideFlight: 700,
	glideMax: 1500,
	station: 760,
	pop: 560,
	ping: 900,
	card: 760,
	drop: 460,
	shield: 800,
	ripple: 1100,
	travel: 520,
	burst: 1500,
	shimmer: 2600,
	banner: 2200,
	epidemicTail: 1000,
	finale: 2600,
	reducedHold: 3200
} as const;

/** A sequence is squeezed to fit this, but never below `MIN_SCALE` of its natural length. */
export const MAX_LENGTH = 7000;
export const MIN_SCALE = 0.45;

export const EPIDEMIC_STEPS = ['Increase', 'Infect', 'Intensify'] as const;

let cueCounter = 0;

function cubeKey(city: CityId, color: Color): string {
	return `${city}:${COLORS.indexOf(color)}`;
}

interface Replay {
	/** Pile slot of each placed cube, by event index. */
	placed: Map<number, number>;
	/** Ghost slots of each treatment, by event index. */
	treated: Map<number, { from: number; count: number }>;
	/** Outbreak counter after each outbreak event, by event index. */
	outbreaks: Map<number, number>;
}

export function replayBatch(events: readonly GameEvent[], view: PlayerView): Replay {
	const counts = new Map<string, number>();
	const read = (city: CityId, color: Color) =>
		counts.get(cubeKey(city, color)) ?? view.cities[city]?.cubes[COLORS.indexOf(color)] ?? 0;
	const out: Replay = { placed: new Map(), treated: new Map(), outbreaks: new Map() };
	let outbreaks = view.outbreaks;
	for (let i = events.length - 1; i >= 0; i--) {
		const ev = events[i];
		if (ev.type === 'CubePlaced') {
			const before = Math.max(0, read(ev.city, ev.color) - 1);
			out.placed.set(i, Math.min(2, before));
			counts.set(cubeKey(ev.city, ev.color), before);
		} else if (ev.type === 'Treated') {
			const after = read(ev.city, ev.color);
			out.treated.set(i, { from: Math.min(2, after), count: Math.min(3, ev.removed) });
			counts.set(cubeKey(ev.city, ev.color), after + ev.removed);
		} else if (ev.type === 'Outbreak') {
			out.outbreaks.set(i, outbreaks);
			outbreaks = Math.max(0, outbreaks - 1);
		}
	}
	return out;
}

function glideDuration(a: Point, b: Point, route: 'walk' | 'flight', wrap: boolean): number {
	const px = wrap ? 700 : Math.hypot(b.x - a.x, b.y - a.y);
	const ms = route === 'walk' ? TIMING.glideWalk + px * 1.4 : TIMING.glideFlight + px * 0.7;
	return Math.round(Math.min(TIMING.glideMax, ms));
}

/** Scales every cue's start and length so the whole sequence fits; returns the scale used. */
export function compress(cues: Cue[], maxLength = MAX_LENGTH, minScale = MIN_SCALE): number {
	const length = cues.reduce((m, c) => Math.max(m, c.at + c.dur), 0);
	if (length <= maxLength) return 1;
	const scale = Math.max(minScale, maxLength / length);
	for (const cue of cues) {
		cue.at = Math.round(cue.at * scale);
		cue.dur = Math.max(1, Math.round(cue.dur * scale));
		if (cue.kind === 'banner') cue.marks = cue.marks.map((m) => Math.round(m * scale));
	}
	return scale;
}

function lengthOf(cues: readonly Cue[]): number {
	return cues.reduce((m, c) => Math.max(m, c.at + c.dur), 0);
}

function banner(
	tone: BannerCue['tone'],
	title: string,
	detail: string | null,
	color: Color | null = null
): Omit<BannerCue, 'id' | 'at' | 'dur'> {
	return { kind: 'banner', tone, title, detail, color, steps: [], marks: [] };
}

function curedCount(view: PlayerView): number {
	return view.cures.filter((c) => c !== 'Uncured').length;
}

function finish(cues: Cue[], events: readonly GameEvent[]): Timeline {
	return {
		cues,
		length: lengthOf(cues),
		important: events.some((e) => e.type === 'Won' || e.type === 'Lost')
	};
}

export function buildTimeline(
	events: readonly GameEvent[],
	ctx: TimelineContext,
	options: TimelineOptions
): Timeline {
	return options.reduced ? reducedTimeline(events, ctx) : fullTimeline(events, ctx);
}

function fullTimeline(events: readonly GameEvent[], ctx: TimelineContext): Timeline {
	const { cities, view, points } = ctx;
	const replay = replayBatch(events, view);
	const cues: Cue[] = [];
	const add = <T extends CueInit>(cue: T): Cue => {
		const made = { ...cue, id: ++cueCounter } as Cue;
		cues.push(made);
		return made;
	};
	const adjacent = (a: CityId, b: CityId) => cities[a]?.adjacent.includes(b) ?? false;

	let t = 0;
	let epidemic: BannerCue | null = null;
	let chain: { city: CityId; fan: number }[] = [];

	const closeEpidemic = () => {
		if (!epidemic) return;
		epidemic.dur = Math.max(TIMING.banner, t - epidemic.at + TIMING.epidemicTail);
		epidemic = null;
	};

	/** The outbreak that spreads into `city`, if the previous events belong to a chain. */
	const parentOf = (city: CityId) => {
		while (chain.length > 0 && !adjacent(chain[chain.length - 1].city, city)) chain.pop();
		return chain.length > 0 ? chain[chain.length - 1] : null;
	};

	/** When an effect at `city` can start, adding the pulse that carries an outbreak to it. */
	const arrive = (city: CityId, color: Color): number => {
		const parent = parentOf(city);
		if (!parent) return t;
		add({ kind: 'travel', at: parent.fan, dur: TIMING.travel, from: parent.city, to: city, color });
		return Math.max(t, parent.fan + TIMING.travel - 60);
	};

	events.forEach((ev, i) => {
		switch (ev.type) {
			case 'Moved': {
				const from = cities[ev.from];
				const to = cities[ev.to];
				if (!from || !to || ev.from === ev.to) break;
				const route = from.adjacent.includes(ev.to) ? 'walk' : 'flight';
				const dur = glideDuration(points[ev.from], points[ev.to], route, Math.abs(from.lon - to.lon) > 180);
				add({ kind: 'glide', at: t, dur, player: ev.player, from: ev.from, to: ev.to, route });
				t += dur + 100;
				break;
			}
			case 'StationBuilt':
				add({ kind: 'station', at: t, dur: TIMING.station, city: ev.city, removedFrom: ev.removed_from });
				t += 520;
				break;
			case 'Treated': {
				const ghost = replay.treated.get(i);
				if (ghost) {
					add({ kind: 'pop', at: t, dur: TIMING.pop, city: ev.city, color: ev.color, ...ghost });
					t += 300;
				}
				break;
			}
			case 'KnowledgeShared':
				add({ kind: 'ping', at: t, dur: TIMING.ping, city: ev.city, tone: 'share', color: cities[ev.city]?.color ?? null });
				t += 300;
				break;
			case 'CureDiscovered': {
				const where = view.players[ev.player]?.location;
				if (where !== undefined) add({ kind: 'burst', at: t, dur: TIMING.burst, city: where, color: ev.color });
				add({
					at: t + 150,
					dur: TIMING.banner,
					...banner('cure', `${diseaseName(ev.color)} cure found`, `${curedCount(view)} of 4 diseases cured`, ev.color)
				});
				t += 1300;
				break;
			}
			case 'Eradicated':
				add({ kind: 'shimmer', at: t, dur: TIMING.shimmer, color: ev.color });
				add({
					at: t + 200,
					dur: TIMING.banner + 300,
					...banner('eradicated', `${diseaseName(ev.color)} eradicated`, 'Its cubes can never be placed again', ev.color)
				});
				t += 1500;
				break;
			case 'EventPlayed':
				add({ at: t, dur: TIMING.banner - 600, ...banner('event', eventName(ev.event), 'Event played') });
				t += 450;
				break;
			case 'EpidemicDrawn': {
				closeEpidemic();
				chain = [];
				add({ kind: 'wash', at: t, dur: 2200, tone: 'epidemic' });
				epidemic = add({
					at: t,
					dur: TIMING.banner,
					...banner('epidemic', 'Epidemic!', null),
					steps: [...EPIDEMIC_STEPS]
				}) as BannerCue;
				t += 850;
				break;
			}
			case 'EpidemicIncrease':
				if (epidemic) epidemic.marks[0] = t - epidemic.at;
				t += 800;
				break;
			case 'EpidemicInfect':
				chain = [];
				if (epidemic) epidemic.marks[1] = t - epidemic.at;
				add({ kind: 'card', at: t, dur: TIMING.card, city: ev.city, epidemic: true });
				t += TIMING.card - 100;
				break;
			case 'EpidemicIntensify':
				if (epidemic) {
					epidemic.marks[2] = t - epidemic.at;
					t += 800;
					closeEpidemic();
				} else {
					add({ at: t, dur: TIMING.banner, ...banner('intensify', 'Intensify', 'Discarded infection cards go back on top') });
					t += 500;
				}
				break;
			case 'InfectionCardDrawn':
				chain = [];
				add({ kind: 'card', at: t, dur: TIMING.card, city: ev.city, epidemic: false });
				t += TIMING.card - 100;
				break;
			case 'CubePlaced': {
				const at = arrive(ev.city, ev.color);
				add({ kind: 'drop', at, dur: TIMING.drop, city: ev.city, color: ev.color, index: replay.placed.get(i) ?? 0 });
				t = at + 280;
				break;
			}
			case 'Prevented': {
				const at = arrive(ev.city, ev.color);
				add({ kind: 'shield', at, dur: TIMING.shield, city: ev.city, color: ev.color, by: ev.by });
				t = at + 420;
				break;
			}
			case 'Outbreak': {
				const at = arrive(ev.city, ev.color);
				const value = replay.outbreaks.get(i) ?? view.outbreaks;
				add({ kind: 'ripple', at, dur: TIMING.ripple, city: ev.city, color: ev.color, value });
				add({ kind: 'counter', at: at + 250, dur: 900, value });
				chain.push({ city: ev.city, fan: at + 140 });
				t = at + 420;
				break;
			}
			case 'Won':
				closeEpidemic();
				add({ kind: 'wash', at: t, dur: TIMING.finale, tone: 'win' });
				add({ at: t + 200, dur: TIMING.finale - 200, ...banner('win', 'Victory!', 'All four diseases are cured') });
				t += TIMING.finale;
				break;
			case 'Lost':
				closeEpidemic();
				add({ kind: 'wash', at: t, dur: TIMING.finale, tone: 'loss' });
				add({ at: t + 200, dur: TIMING.finale - 200, ...banner('loss', 'Defeat', lossText(ev.reason)) });
				t += TIMING.finale;
				break;
			default:
				break;
		}
	});
	closeEpidemic();
	compress(cues);
	return finish(cues, events);
}

/**
 * Reduced motion: nothing moves, so there is nothing to wait for. Headlines appear at once and
 * stay up for a fixed time; the board shows the final state straight away.
 */
function reducedTimeline(events: readonly GameEvent[], ctx: TimelineContext): Timeline {
	const { view } = ctx;
	const cues: Cue[] = [];
	const add = (cue: CueInit) => cues.push({ ...cue, id: ++cueCounter } as Cue);
	const hold = TIMING.reducedHold;
	let outbreaks = 0;
	for (const ev of events) {
		switch (ev.type) {
			case 'Outbreak':
				outbreaks += 1;
				break;
			case 'EpidemicDrawn':
				add({ at: 0, dur: hold, ...banner('epidemic', 'Epidemic!', null), steps: [...EPIDEMIC_STEPS], marks: [0, 0, 0] });
				break;
			case 'EpidemicIntensify':
				if (!events.some((e) => e.type === 'EpidemicDrawn')) {
					add({ at: 0, dur: hold, ...banner('intensify', 'Intensify', 'Discarded infection cards go back on top') });
				}
				break;
			case 'CureDiscovered':
				add({ at: 0, dur: hold, ...banner('cure', `${diseaseName(ev.color)} cure found`, `${curedCount(view)} of 4 diseases cured`, ev.color) });
				break;
			case 'Eradicated':
				add({ at: 0, dur: hold, ...banner('eradicated', `${diseaseName(ev.color)} eradicated`, 'Its cubes can never be placed again', ev.color) });
				break;
			case 'EventPlayed':
				add({ at: 0, dur: hold, ...banner('event', eventName(ev.event), 'Event played') });
				break;
			default:
				break;
		}
	}
	if (outbreaks > 0) add({ kind: 'counter', at: 0, dur: hold, value: view.outbreaks });
	return finish(cues, events);
}
