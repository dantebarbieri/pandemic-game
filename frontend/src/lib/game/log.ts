// Readable sentences for engine events (original wording), plus map highlights.

import type { CityId, GameEvent, PlayerCard } from '#lib/play/types.ts';
import { diseaseName, eventName, lossText } from '#lib/game/info.ts';
import { describeStep } from '#lib/game/describe.ts';

export type LogTone = 'info' | 'turn' | 'good' | 'bad' | 'warn';

export interface LogLine {
	text: string;
	tone: LogTone;
}

export interface LogContext {
	city(id: CityId): string;
	seat(seat: number): string;
}

function cubes(n: number): string {
	return n === 1 ? '1 cube' : `${n} cubes`;
}

function cardName(card: PlayerCard | null, ctx: LogContext): string {
	if (!card) return 'a card';
	if (card.type === 'City') return ctx.city(card.value);
	if (card.type === 'Event') return eventName(card.value);
	return 'an epidemic card';
}

export function describeEvent(ev: GameEvent, ctx: LogContext): LogLine {
	const s = ctx.seat;
	const c = ctx.city;
	switch (ev.type) {
		case 'GameStarted':
			return {
				text: `The game begins. ${s(ev.first_player)} goes first${ev.first_player_random ? ' (chosen at random)' : ' (holds the highest-population city card)'}.`,
				tone: 'turn'
			};
		case 'TurnStarted':
			return { text: `${s(ev.player)}\u2019s turn begins.`, tone: 'turn' };
		case 'Moved':
			return {
				text:
					ev.by === ev.player
						? `${s(ev.player)} moves from ${c(ev.from)} to ${c(ev.to)}.`
						: `${s(ev.by)} moves ${s(ev.player)} from ${c(ev.from)} to ${c(ev.to)}.`,
				tone: 'info'
			};
		case 'StationBuilt':
			return {
				text:
					ev.removed_from === null
						? `A research station is built in ${c(ev.city)}.`
						: `A research station is built in ${c(ev.city)}, taken from ${c(ev.removed_from)}.`,
				tone: 'info'
			};
		case 'Treated':
			return {
				text: `${s(ev.player)} removes ${cubes(ev.removed)} of ${diseaseName(ev.color).toLowerCase()} from ${c(ev.city)}.`,
				tone: 'info'
			};
		case 'KnowledgeShared':
			return {
				text: `${s(ev.giver)} gives the ${c(ev.city)} card to ${s(ev.receiver)}.`,
				tone: 'info'
			};
		case 'CureDiscovered':
			return {
				text: `${s(ev.player)} discovers the ${diseaseName(ev.color).toLowerCase()} cure.`,
				tone: 'good'
			};
		case 'Eradicated':
			return { text: `The ${diseaseName(ev.color).toLowerCase()} disease is eradicated.`, tone: 'good' };
		case 'CardDrawn':
			return { text: `${s(ev.player)} draws ${cardName(ev.card, ctx)}.`, tone: 'info' };
		case 'EpidemicDrawn':
			return { text: `${s(ev.player)} draws an epidemic card!`, tone: 'bad' };
		case 'EpidemicIncrease':
			return { text: `Epidemic: the infection rate rises to ${ev.infection_rate}.`, tone: 'bad' };
		case 'EpidemicInfect':
			return { text: `Epidemic: ${c(ev.city)} is hit hard.`, tone: 'bad' };
		case 'EpidemicIntensify':
			return {
				text: 'Epidemic: the infection discard pile is reshuffled onto the infection deck.',
				tone: 'bad'
			};
		case 'InfectionCardDrawn':
			return { text: `Infection card: ${c(ev.city)}.`, tone: 'info' };
		case 'CubePlaced':
			return {
				text: `${c(ev.city)} gains a ${diseaseName(ev.color).toLowerCase()} cube.`,
				tone: 'warn'
			};
		case 'Prevented': {
			const why =
				ev.by === 'Eradicated'
					? 'the disease is eradicated'
					: ev.by === 'Quarantine'
						? 'quarantine holds'
						: 'the Medic is present';
			return {
				text: `No ${diseaseName(ev.color).toLowerCase()} cube lands in ${c(ev.city)}: ${why}.`,
				tone: 'good'
			};
		}
		case 'Outbreak':
			return {
				text: `Outbreak in ${c(ev.city)}! ${diseaseName(ev.color)} spreads to its neighbors.`,
				tone: 'bad'
			};
		case 'EventPlayed':
			return { text: `${s(ev.player)} plays ${eventName(ev.event)}.`, tone: 'good' };
		case 'EventStored':
			return { text: `${s(ev.player)} sets aside ${eventName(ev.event)}.`, tone: 'info' };
		case 'ForecastStarted':
			return { text: `${s(ev.player)} looks at the top infection cards.`, tone: 'info' };
		case 'ForecastDone':
			return { text: `${s(ev.player)} puts the infection cards back in a new order.`, tone: 'info' };
		case 'Discarded':
			return { text: `${s(ev.player)} discards ${cardName(ev.card, ctx)}.`, tone: 'info' };
		case 'RequestMade':
			return { text: `${s(ev.requester)} asks ${s(ev.responder)} for consent.`, tone: 'info' };
		case 'RequestApproved':
			return { text: 'The request is approved.', tone: 'info' };
		case 'RequestDeclined':
			return { text: 'The request is declined.', tone: 'warn' };
		case 'RequestCanceled':
		case 'RequestCancelled':
			return { text: 'The request is withdrawn.', tone: 'info' };
		case 'Skipped':
			return {
				text:
					ev.what === 'infection'
						? 'The infection step is skipped.'
						: `Skipped: ${ev.what}.`,
				tone: 'good'
			};
		case 'Won':
			return { text: 'All four diseases are cured. The team wins!', tone: 'good' };
		case 'PlanUndone': {
			const by = ev.by === ev.actor ? '' : ` (undone by ${s(ev.by)})`;
			return {
				text: `${s(ev.actor)} took back: ${describeStep(ev.action, ctx, ev.actor)}${by}.`,
				tone: 'warn'
			};
		}
		case 'PlanReset':
			return {
				text: `${s(ev.by)} reset ${ev.steps} step${ev.steps === 1 ? '' : 's'}${ev.barrier ? ' (back to just after the Forecast)' : ''}.`,
				tone: 'warn'
			};
		case 'Lost':
			return { text: `The team loses. ${lossText(ev.reason)}`, tone: 'bad' };
	}
}

export type Highlight = 'outbreak' | 'infect' | 'epidemic' | 'move' | 'station' | 'treat';

/** Cities touched by a batch of events, for a short-lived emphasis ring on the map. */
export function highlightCities(events: readonly GameEvent[]): Map<CityId, Highlight> {
	const out = new Map<CityId, Highlight>();
	const mark = (city: CityId, kind: Highlight) => {
		const prev = out.get(city);
		if (prev === 'outbreak' || prev === 'epidemic') return;
		out.set(city, kind);
	};
	for (const ev of events) {
		switch (ev.type) {
			case 'Moved':
				mark(ev.to, 'move');
				break;
			case 'StationBuilt':
				mark(ev.city, 'station');
				break;
			case 'Treated':
				mark(ev.city, 'treat');
				break;
			case 'InfectionCardDrawn':
			case 'CubePlaced':
				mark(ev.city, 'infect');
				break;
			case 'EpidemicInfect':
				mark(ev.city, 'epidemic');
				break;
			case 'Outbreak':
				mark(ev.city, 'outbreak');
				break;
			default:
				break;
		}
	}
	return out;
}

export interface LogBatch {
	id: number;
	/** Seat that submitted the action, if known. */
	actor: number | null;
	events: GameEvent[];
}

/** Keep only the newest `limit` batches. */
export function appendBatch(batches: readonly LogBatch[], batch: LogBatch, limit = 60): LogBatch[] {
	const next = [...batches, batch];
	return next.length > limit ? next.slice(next.length - limit) : next;
}

export interface BatchSummary {
	outbreaks: number;
	epidemics: number;
	headline: LogTone;
}

export function summarizeBatch(events: readonly GameEvent[]): BatchSummary {
	const outbreaks = events.filter((e) => e.type === 'Outbreak').length;
	const epidemics = events.filter((e) => e.type === 'EpidemicDrawn').length;
	const lost = events.some((e) => e.type === 'Lost');
	return {
		outbreaks,
		epidemics,
		headline: lost || outbreaks > 0 || epidemics > 0 ? 'bad' : 'info'
	};
}
