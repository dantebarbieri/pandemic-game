import { describe, expect, it } from 'vitest';
import { describeAction } from '../describe';
import { appendBatch, describeEvent, highlightCities, summarizeBatch, type LogContext } from '../log';
import type { GameEvent } from '#lib/play/types.ts';

const ctx: LogContext = {
	city: (id) => ['Atlanta', 'Paris', 'Tokyo'][id] ?? `city ${id}`,
	seat: (s) => ['Ana', 'Ben', 'Cy'][s] ?? `Player ${s + 1}`
};

describe('describeEvent', () => {
	it('reads moves made by the owner and by someone else', () => {
		const own = describeEvent({ type: 'Moved', player: 0, by: 0, from: 0, to: 1 }, ctx);
		expect(own.text).toBe('Ana moves from Atlanta to Paris.');
		const other = describeEvent({ type: 'Moved', player: 1, by: 2, from: 1, to: 2 }, ctx);
		expect(other.text).toBe('Cy moves Ben from Paris to Tokyo.');
	});

	it('marks outbreaks, epidemics and the end of the game as bad news', () => {
		expect(describeEvent({ type: 'Outbreak', city: 1, color: 'Blue' }, ctx)).toMatchObject({
			text: 'Outbreak in Paris! Blue spreads to its neighbors.',
			tone: 'bad'
		});
		expect(describeEvent({ type: 'EpidemicDrawn', player: 0 }, ctx).tone).toBe('bad');
		expect(describeEvent({ type: 'Lost', reason: 'OutbreaksReached8' }, ctx).text).toContain('Eight outbreaks');
		expect(describeEvent({ type: 'Won' }, ctx).tone).toBe('good');
	});

	it('handles hidden and visible drawn cards', () => {
		expect(describeEvent({ type: 'CardDrawn', player: 1, card: null }, ctx).text).toBe('Ben draws a card.');
		expect(
			describeEvent({ type: 'CardDrawn', player: 1, card: { type: 'City', value: 2 } }, ctx).text
		).toBe('Ben draws Tokyo.');
	});

	it('uses singular and plural cube wording', () => {
		const one = describeEvent({ type: 'Treated', player: 0, city: 0, color: 'Red', removed: 1 }, ctx);
		const three = describeEvent({ type: 'Treated', player: 0, city: 0, color: 'Red', removed: 3 }, ctx);
		expect(one.text).toContain('1 cube of');
		expect(three.text).toContain('3 cubes of');
	});

	it('describes every event type with some text', () => {
		const events: GameEvent[] = [
			{ type: 'GameStarted', first_player: 0, first_player_random: false },
			{ type: 'TurnStarted', player: 1 },
			{ type: 'StationBuilt', city: 0, removed_from: 2 },
			{ type: 'KnowledgeShared', giver: 0, receiver: 1, city: 1 },
			{ type: 'CureDiscovered', player: 0, color: 'Black', cards: [] },
			{ type: 'Eradicated', color: 'Yellow' },
			{ type: 'EpidemicIncrease', infection_rate: 3 },
			{ type: 'EpidemicInfect', city: 1 },
			{ type: 'EpidemicIntensify' },
			{ type: 'InfectionCardDrawn', city: 1 },
			{ type: 'CubePlaced', city: 1, color: 'Blue' },
			{ type: 'Prevented', city: 1, color: 'Blue', by: 'Medic' },
			{ type: 'EventPlayed', player: 0, event: 'Airlift' },
			{ type: 'EventStored', player: 0, event: 'Forecast' },
			{ type: 'ForecastStarted', player: 0 },
			{ type: 'ForecastDone', player: 0 },
			{ type: 'Discarded', player: 0, card: { type: 'Epidemic' } },
			{ type: 'RequestMade', requester: 0, responder: 1 },
			{ type: 'RequestApproved' },
			{ type: 'RequestDeclined' },
			{ type: 'RequestCancelled' },
			{ type: 'Skipped', what: 'infection' }
		];
		for (const ev of events) expect(describeEvent(ev, ctx).text.length).toBeGreaterThan(5);
	});
});

describe('highlightCities', () => {
	it('keeps the strongest highlight per city', () => {
		const map = highlightCities([
			{ type: 'Outbreak', city: 1, color: 'Blue' },
			{ type: 'CubePlaced', city: 1, color: 'Blue' },
			{ type: 'Moved', player: 0, by: 0, from: 0, to: 2 }
		]);
		expect(map.get(1)).toBe('outbreak');
		expect(map.get(2)).toBe('move');
		expect(map.has(0)).toBe(false);
	});
});

describe('batches', () => {
	it('keeps only the newest batches', () => {
		let list = appendBatch([], { id: 1, actor: 0, events: [] }, 2);
		list = appendBatch(list, { id: 2, actor: 0, events: [] }, 2);
		list = appendBatch(list, { id: 3, actor: 1, events: [] }, 2);
		expect(list.map((b) => b.id)).toEqual([2, 3]);
	});

	it('summarizes dramatic batches', () => {
		const calm = summarizeBatch([{ type: 'TurnStarted', player: 0 }]);
		expect(calm).toEqual({ outbreaks: 0, epidemics: 0, headline: 'info' });
		const wild = summarizeBatch([
			{ type: 'EpidemicDrawn', player: 0 },
			{ type: 'Outbreak', city: 0, color: 'Red' },
			{ type: 'Outbreak', city: 1, color: 'Red' }
		]);
		expect(wild).toEqual({ outbreaks: 2, epidemics: 1, headline: 'bad' });
	});
});

describe('describeAction', () => {
	it('phrases consent requests in plain words', () => {
		expect(describeAction({ type: 'Move', target: 1, mv: { type: 'Direct', to: 2 } }, ctx)).toBe(
			'move Ben\u2019s pawn to Tokyo on a direct flight'
		);
		expect(describeAction({ type: 'ShareKnowledge', giver: 0, receiver: 2, city: 1 }, ctx)).toBe(
			'have Ana give the Paris card to Cy'
		);
		expect(
			describeAction({ type: 'PlayEvent', play: { type: 'Airlift', target: 2, to: 0 } }, ctx)
		).toBe('airlift Cy\u2019s pawn to Atlanta');
	});
});
