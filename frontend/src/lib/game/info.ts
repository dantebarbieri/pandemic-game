// Static presentation data: names, colours, one-line explanations (original wording).

import type { Color, EventKind, LossReason, Role } from '#lib/play/types.ts';
import { COLORS } from '#lib/play/types.ts';

export type MarkerShape = 'circle' | 'triangle' | 'square' | 'diamond';

export interface DiseaseInfo {
	name: string;
	/** One-letter cue so colour is never the only signal. */
	letter: string;
	shape: MarkerShape;
	cssVar: string;
	/** Text colour that reads on top of `cssVar`. */
	ink: string;
	/** Light and dark ends of the card-band gradient (theme independent, like printed cards). */
	hi: string;
	lo: string;
	/** Rough area of the world the colour covers. */
	region: string;
}

export const DISEASES: Record<Color, DiseaseInfo> = {
	Blue: {
		name: 'Blue',
		letter: 'B',
		shape: 'circle',
		cssVar: 'var(--disease-blue)',
		ink: '#ffffff',
		hi: '#6aaeff',
		lo: '#2358c4',
		region: 'North Atlantic rim'
	},
	Yellow: {
		name: 'Yellow',
		letter: 'Y',
		shape: 'triangle',
		cssVar: 'var(--disease-yellow)',
		ink: '#1d1700',
		hi: '#ffe27d',
		lo: '#d19600',
		region: 'Africa and South America'
	},
	Black: {
		name: 'Black',
		letter: 'K',
		shape: 'square',
		cssVar: 'var(--disease-black)',
		ink: '#ffffff',
		hi: '#626a8a',
		lo: '#181b26',
		region: 'Middle East and South Asia'
	},
	Red: {
		name: 'Red',
		letter: 'R',
		shape: 'diamond',
		cssVar: 'var(--disease-red)',
		ink: '#ffffff',
		hi: '#ff7d70',
		lo: '#b8241c',
		region: 'East Asia and the Pacific'
	}
};

export function colorIndex(color: Color): number {
	return COLORS.indexOf(color);
}

/** SVG path for a disease marker centred on (cx, cy) with "radius" r. */
export function markerPath(shape: MarkerShape, cx: number, cy: number, r: number): string {
	const f = (n: number) => Number(n.toFixed(2));
	switch (shape) {
		case 'circle':
			return `M${f(cx - r)} ${f(cy)}a${f(r)} ${f(r)} 0 1 0 ${f(2 * r)} 0a${f(r)} ${f(r)} 0 1 0 ${f(-2 * r)} 0Z`;
		case 'triangle':
			return `M${f(cx)} ${f(cy - r * 1.1)}L${f(cx + r * 1.05)} ${f(cy + r * 0.85)}L${f(cx - r * 1.05)} ${f(cy + r * 0.85)}Z`;
		case 'square':
			return `M${f(cx - r * 0.9)} ${f(cy - r * 0.9)}h${f(r * 1.8)}v${f(r * 1.8)}h${f(-r * 1.8)}Z`;
		case 'diamond':
			return `M${f(cx)} ${f(cy - r * 1.2)}L${f(cx + r * 1.1)} ${f(cy)}L${f(cx)} ${f(cy + r * 1.2)}L${f(cx - r * 1.1)} ${f(cy)}Z`;
	}
}

export interface RoleInfo {
	name: string;
	fill: string;
	text: string;
	ability: string;
	/** A few words that sum the role up, for badges and tooltips. */
	tagline: string;
	/** Name of the emblem in `#lib/art/icons.ts`. */
	glyph: RoleGlyph;
}

export type RoleGlyph =
	| 'role-planner'
	| 'role-dispatcher'
	| 'role-medic'
	| 'role-ops'
	| 'role-quarantine'
	| 'role-researcher'
	| 'role-scientist';

export const ROLE_INFO: Record<Role, RoleInfo> = {
	ContingencyPlanner: {
		name: 'Contingency Planner',
		fill: '#2fb5b0',
		text: '#04201f',
		tagline: 'Keeps an event in reserve',
		glyph: 'role-planner',
		ability:
			'Spends an action to set one used event card aside from the discard pile; playing it later removes it from the game.'
	},
	Dispatcher: {
		name: 'Dispatcher',
		fill: '#d462b5',
		text: '#2a0720',
		tagline: 'Moves the whole team',
		glyph: 'role-dispatcher',
		ability:
			'Can move any pawn using their own cards for the cost, or send a pawn to a city that holds another pawn.'
	},
	Medic: {
		name: 'Medic',
		fill: '#ef8a2b',
		text: '#2c1500',
		tagline: 'Clears a whole color at once',
		glyph: 'role-medic',
		ability:
			'Treating clears every cube of one color at once; for cured diseases, cubes vanish from the medic\u2019s city and stay out.'
	},
	OperationsExpert: {
		name: 'Operations Expert',
		fill: '#52b858',
		text: '#06200a',
		tagline: 'Builds anywhere, flies from stations',
		glyph: 'role-ops',
		ability:
			'Builds a station without a card, and once per turn can travel from a station to any city by discarding any city card.'
	},
	QuarantineSpecialist: {
		name: 'Quarantine Specialist',
		fill: '#9aa83a',
		text: '#1c2000',
		tagline: 'Shields a city and its neighbors',
		glyph: 'role-quarantine',
		ability: 'Blocks new cubes and outbreaks in their own city and in every neighboring city.'
	},
	Researcher: {
		name: 'Researcher',
		fill: '#b47c4f',
		text: '#241100',
		tagline: 'Shares any city card',
		glyph: 'role-researcher',
		ability: 'When sharing knowledge, can hand over any city card from their hand, not just the matching one.'
	},
	Scientist: {
		name: 'Scientist',
		fill: '#e9ecf2',
		text: '#10141b',
		tagline: 'Cures with one card fewer',
		glyph: 'role-scientist',
		ability: 'Needs only four cards of one color, instead of five, to discover a cure.'
	}
};

/** Seat avatar colours for places where roles are not known yet (the lobby). Decorative only. */
export const SEAT_COLORS = [
	{ fill: '#e07a5f', text: '#2b0f08' },
	{ fill: '#5fa8d3', text: '#071b29' },
	{ fill: '#81b29a', text: '#0b211a' },
	{ fill: '#e5b94a', text: '#2a2006' },
	{ fill: '#a98bd6', text: '#1c0f33' },
	{ fill: '#d98ab3', text: '#2e0b1e' }
] as const;

export function seatColor(seat: number) {
	return SEAT_COLORS[((seat % SEAT_COLORS.length) + SEAT_COLORS.length) % SEAT_COLORS.length];
}

/** First letter of a display name (uppercased), or "?" for an empty one. */
export function initialOf(name: string): string {
	const first = Array.from(name.trim())[0];
	return first ? first.toUpperCase() : '?';
}

export const EVENT_INFO: Record<EventKind, { name: string; short: string }> = {
	Airlift: { name: 'Airlift', short: 'Move any one pawn to any city.' },
	Forecast: {
		name: 'Forecast',
		short: 'Peek at the top six infection cards and put them back in any order.'
	},
	GovernmentGrant: {
		name: 'Government Grant',
		short: 'Build a research station in any city without a station.'
	},
	OneQuietNight: { name: 'One Quiet Night', short: 'Skip the next infection step entirely.' },
	ResilientPopulation: {
		name: 'Resilient Population',
		short: 'Take one card out of the infection discard pile for good.'
	}
};

/** Compact population for a card footer: 22.3M, 850K. */
export function formatPopulation(n: number): string {
	if (!Number.isFinite(n) || n <= 0) return '\u2013';
	if (n >= 1_000_000) {
		const m = n / 1_000_000;
		return `${m >= 10 ? Math.round(m) : Number(m.toFixed(1))}M`;
	}
	if (n >= 1_000) return `${Math.round(n / 1_000)}K`;
	return String(n);
}

export function roleName(role: Role): string {
	return ROLE_INFO[role].name;
}

export function eventName(kind: EventKind): string {
	return EVENT_INFO[kind].name;
}

export function diseaseName(color: Color): string {
	return DISEASES[color].name;
}

export function lossText(reason: LossReason): string {
	if (reason === 'OutbreaksReached8') return 'Eight outbreaks were reached.';
	if (reason === 'PlayerDeckExhausted') return 'The player deck ran out of cards.';
	return `The ${diseaseName(reason.CubesExhausted.color).toLowerCase()} cubes ran out.`;
}
