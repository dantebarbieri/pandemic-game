// Effect cues: the small, timed pieces an event batch is turned into. Times are in milliseconds
// relative to the start of the batch's sequence.

import type { CityId, Color, PlayerId, PreventedBy } from '#lib/play/types.ts';

export type BannerTone = 'epidemic' | 'intensify' | 'cure' | 'eradicated' | 'event' | 'win' | 'loss';

interface CueBase {
	id: number;
	/** Start, in ms after the sequence begins. */
	at: number;
	/** Length in ms. */
	dur: number;
}

/** A pawn travelling between two cities, along a route (adjacent cities) or a flight arc. */
export interface GlideCue extends CueBase {
	kind: 'glide';
	player: PlayerId;
	from: CityId;
	to: CityId;
	route: 'walk' | 'flight';
}

export interface StationCue extends CueBase {
	kind: 'station';
	city: CityId;
	removedFrom: CityId | null;
}

/** A cube placed on a city; `index` is its position (0-2) in that colour's pile. */
export interface DropCue extends CueBase {
	kind: 'drop';
	city: CityId;
	color: Color;
	index: number;
}

/** Cubes taken off a city: ghosts fade out at pile positions `from` .. `from + count - 1`. */
export interface PopCue extends CueBase {
	kind: 'pop';
	city: CityId;
	color: Color;
	from: number;
	count: number;
}

/** An infection card flying from the deck to a city. */
export interface CardCue extends CueBase {
	kind: 'card';
	city: CityId;
	epidemic: boolean;
}

/** An outbreak: a shockwave from the city; `value` is the outbreak count once it has happened. */
export interface RippleCue extends CueBase {
	kind: 'ripple';
	city: CityId;
	color: Color;
	value: number;
}

/** The spread of an outbreak travelling along one connection. */
export interface TravelCue extends CueBase {
	kind: 'travel';
	from: CityId;
	to: CityId;
	color: Color;
}

/** A cube that was stopped from being placed. */
export interface ShieldCue extends CueBase {
	kind: 'shield';
	city: CityId;
	color: Color;
	by: PreventedBy;
}

export type PingTone = 'share' | 'cure';

export interface PingCue extends CueBase {
	kind: 'ping';
	city: CityId;
	tone: PingTone;
	color: Color | null;
}

/** The big burst around a newly cured disease's city. */
export interface BurstCue extends CueBase {
	kind: 'burst';
	city: CityId;
	color: Color;
}

/** A calm shimmer over the whole map when a disease is eradicated. */
export interface ShimmerCue extends CueBase {
	kind: 'shimmer';
	color: Color;
}

/** Outbreak counter bump; `value` is the count once it has happened. */
export interface CounterCue extends CueBase {
	kind: 'counter';
	value: number;
}

/** A full-board tint: the red epidemic wash, or the cold wash of a loss. */
export interface WashCue extends CueBase {
	kind: 'wash';
	tone: 'epidemic' | 'loss' | 'win';
}

/**
 * A headline. `marks` (epidemic banners) are the offsets, in ms from the banner's own start,
 * at which its steps light up.
 */
export interface BannerCue extends CueBase {
	kind: 'banner';
	tone: BannerTone;
	title: string;
	detail: string | null;
	color: Color | null;
	steps: string[];
	marks: number[];
}

export type Cue =
	| GlideCue
	| StationCue
	| DropCue
	| PopCue
	| CardCue
	| RippleCue
	| TravelCue
	| ShieldCue
	| PingCue
	| BurstCue
	| ShimmerCue
	| CounterCue
	| WashCue
	| BannerCue;

export type CueKind = Cue['kind'];

type DistributiveOmit<T, K extends PropertyKey> = T extends unknown ? Omit<T, K> : never;
export type CueInit = DistributiveOmit<Cue, 'id'>;

export interface Timeline {
	cues: Cue[];
	/** When the last cue ends, in ms. */
	length: number;
	/** Whether skipping or dropping this timeline would lose something that must be shown. */
	important: boolean;
}
