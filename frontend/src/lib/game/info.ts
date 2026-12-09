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
}

export const DISEASES: Record<Color, DiseaseInfo> = {
	Blue: { name: 'Blue', letter: 'B', shape: 'circle', cssVar: 'var(--disease-blue)', ink: '#ffffff' },
	Yellow: {
		name: 'Yellow',
		letter: 'Y',
		shape: 'triangle',
		cssVar: 'var(--disease-yellow)',
		ink: '#1d1700'
	},
	Black: { name: 'Black', letter: 'K', shape: 'square', cssVar: 'var(--disease-black)', ink: '#ffffff' },
	Red: { name: 'Red', letter: 'R', shape: 'diamond', cssVar: 'var(--disease-red)', ink: '#ffffff' }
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
}

export const ROLE_INFO: Record<Role, RoleInfo> = {
	ContingencyPlanner: {
		name: 'Contingency Planner',
		fill: '#2fb5b0',
		text: '#04201f',
		ability:
			'Spends an action to set one used event card aside from the discard pile; playing it later removes it from the game.'
	},
	Dispatcher: {
		name: 'Dispatcher',
		fill: '#d462b5',
		text: '#2a0720',
		ability:
			'Can move any pawn using their own cards for the cost, or send a pawn to a city that holds another pawn.'
	},
	Medic: {
		name: 'Medic',
		fill: '#ef8a2b',
		text: '#2c1500',
		ability:
			'Treating clears every cube of one color at once; for cured diseases, cubes vanish from the medic\u2019s city and stay out.'
	},
	OperationsExpert: {
		name: 'Operations Expert',
		fill: '#52b858',
		text: '#06200a',
		ability:
			'Builds a station without a card, and once per turn can travel from a station to any city by discarding any city card.'
	},
	QuarantineSpecialist: {
		name: 'Quarantine Specialist',
		fill: '#9aa83a',
		text: '#1c2000',
		ability: 'Blocks new cubes and outbreaks in their own city and in every neighboring city.'
	},
	Researcher: {
		name: 'Researcher',
		fill: '#b47c4f',
		text: '#241100',
		ability: 'When sharing knowledge, can hand over any city card from their hand, not just the matching one.'
	},
	Scientist: {
		name: 'Scientist',
		fill: '#e9ecf2',
		text: '#10141b',
		ability: 'Needs only four cards of one color, instead of five, to discover a cure.'
	}
};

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
