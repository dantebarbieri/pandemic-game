import { describe, expect, it } from 'vitest';
import type { GameEvent } from '#lib/play/types.ts';
import { MAX_LENGTH, MIN_SCALE, buildTimeline, compress, replayBatch } from '../timeline';
import type { BannerCue, Cue, CueKind } from '../types';
import { CITIES, makeContext, makeView } from './fixtures';

const full = (events: GameEvent[], view = makeView()) => buildTimeline(events, makeContext(view), { reduced: false });
const reduced = (events: GameEvent[], view = makeView()) => buildTimeline(events, makeContext(view), { reduced: true });
const kinds = (cues: Cue[], kind: CueKind) => cues.filter((c) => c.kind === kind);

describe('replayBatch', () => {
	it('works out pile slots and the outbreak counter from the final view', () => {
		const view = makeView({
			outbreaks: 2,
			cities: CITIES.map((_, id) => ({ cubes: id === 1 ? [3, 0, 0, 0] : [0, 0, 0, 0], station: false }))
		});
		const events: GameEvent[] = [
			{ type: 'Outbreak', city: 0, color: 'Blue' },
			{ type: 'CubePlaced', city: 1, color: 'Blue' },
			{ type: 'Outbreak', city: 2, color: 'Blue' },
			{ type: 'CubePlaced', city: 1, color: 'Blue' }
		];
		const replay = replayBatch(events, view);
		expect(replay.placed.get(3)).toBe(2);
		expect(replay.placed.get(1)).toBe(1);
		expect(replay.outbreaks.get(2)).toBe(2);
		expect(replay.outbreaks.get(0)).toBe(1);
	});

	it('reports ghost slots for treated cubes', () => {
		const view = makeView({
			cities: CITIES.map((_, id) => ({ cubes: id === 1 ? [1, 0, 0, 0] : [0, 0, 0, 0], station: false }))
		});
		const replay = replayBatch([{ type: 'Treated', player: 0, city: 1, color: 'Blue', removed: 2 }], view);
		expect(replay.treated.get(0)).toEqual({ from: 1, count: 2 });
	});
});

describe('buildTimeline (full motion)', () => {
	it('glides a pawn along a route or a flight', () => {
		const walk = full([{ type: 'Moved', player: 0, by: 0, from: 0, to: 1 }]);
		const flight = full([{ type: 'Moved', player: 0, by: 0, from: 0, to: 3 }]);
		expect(walk.cues[0]).toMatchObject({ kind: 'glide', route: 'walk', from: 0, to: 1 });
		expect(flight.cues[0]).toMatchObject({ kind: 'glide', route: 'flight', from: 0, to: 3 });
		expect(flight.cues[0].dur).toBeGreaterThan(walk.cues[0].dur);
	});

	it('plays an infection card before the cube it places', () => {
		const view = makeView({
			cities: CITIES.map((_, id) => ({ cubes: id === 2 ? [0, 2, 0, 0] : [0, 0, 0, 0], station: false }))
		});
		const t = full(
			[
				{ type: 'InfectionCardDrawn', city: 2 },
				{ type: 'CubePlaced', city: 2, color: 'Yellow' }
			],
			view
		);
		const [card, drop] = [kinds(t.cues, 'card')[0], kinds(t.cues, 'drop')[0]];
		expect(card.at).toBeLessThan(drop.at);
		expect(drop).toMatchObject({ city: 2, color: 'Yellow', index: 1 });
		expect(t.important).toBe(false);
	});

	it('fans an outbreak out to neighbours in order, one level after the other', () => {
		const view = makeView({
			outbreaks: 2,
			cities: CITIES.map((_, id) => ({ cubes: id === 2 ? [3, 0, 0, 0] : [0, 0, 0, 0], station: false }))
		});
		const t = full(
			[
				{ type: 'InfectionCardDrawn', city: 0 },
				{ type: 'Outbreak', city: 0, color: 'Blue' },
				{ type: 'Outbreak', city: 1, color: 'Blue' },
				{ type: 'CubePlaced', city: 2, color: 'Blue' }
			],
			view
		);
		const ripples = kinds(t.cues, 'ripple');
		const travels = kinds(t.cues, 'travel');
		expect(ripples.map((r) => r.kind === 'ripple' && r.city)).toEqual([0, 1]);
		expect(travels.map((r) => r.kind === 'travel' && [r.from, r.to])).toEqual([
			[0, 1],
			[1, 2]
		]);
		expect(ripples[0].at).toBeLessThan(ripples[1].at);
		expect(travels[0].at).toBeLessThanOrEqual(ripples[1].at);
		const counters = kinds(t.cues, 'counter');
		expect(counters.map((c) => c.kind === 'counter' && c.value)).toEqual([1, 2]);
	});

	it('does not treat a fresh infection as part of the previous chain', () => {
		const t = full([
			{ type: 'Outbreak', city: 0, color: 'Blue' },
			{ type: 'InfectionCardDrawn', city: 1 },
			{ type: 'CubePlaced', city: 1, color: 'Blue' }
		]);
		expect(kinds(t.cues, 'travel')).toHaveLength(0);
	});

	it('lights the epidemic steps in order inside one banner', () => {
		const t = full([
			{ type: 'EpidemicDrawn', player: 0 },
			{ type: 'EpidemicIncrease', infection_rate: 3 },
			{ type: 'EpidemicInfect', city: 3 },
			{ type: 'CubePlaced', city: 3, color: 'Black' },
			{ type: 'EpidemicIntensify' }
		]);
		const banners = kinds(t.cues, 'banner') as BannerCue[];
		expect(banners).toHaveLength(1);
		const [banner] = banners;
		expect(banner.steps).toEqual(['Increase', 'Infect', 'Intensify']);
		expect(banner.marks[0]).toBeLessThan(banner.marks[1]);
		expect(banner.marks[1]).toBeLessThan(banner.marks[2]);
		expect(banner.dur).toBeGreaterThanOrEqual(banner.marks[2]);
		expect(kinds(t.cues, 'wash')[0]).toMatchObject({ tone: 'epidemic' });
	});

	it('shows a lone Intensify when the epidemic started in an earlier batch', () => {
		const t = full([{ type: 'EpidemicIntensify' }]);
		expect(kinds(t.cues, 'banner')[0]).toMatchObject({ tone: 'intensify' });
	});

	it('celebrates a cure at the curer and an eradication with a shimmer', () => {
		const view = makeView({ cures: ['Cured', 'Uncured', 'Uncured', 'Uncured'] });
		const t = full(
			[
				{ type: 'CureDiscovered', player: 1, color: 'Blue', cards: [] },
				{ type: 'Eradicated', color: 'Blue' }
			],
			view
		);
		expect(kinds(t.cues, 'burst')[0]).toMatchObject({ city: 1, color: 'Blue' });
		expect(kinds(t.cues, 'shimmer')).toHaveLength(1);
		const tones = (kinds(t.cues, 'banner') as BannerCue[]).map((b) => b.tone);
		expect(tones).toEqual(['cure', 'eradicated']);
	});

	it('marks a finished game as important', () => {
		expect(full([{ type: 'Won' }]).important).toBe(true);
		expect(full([{ type: 'Lost', reason: 'OutbreaksReached8' }]).important).toBe(true);
		expect(full([{ type: 'Won' }]).cues.some((c) => c.kind === 'banner' && c.tone === 'win')).toBe(true);
	});

	it('keeps a long sequence within the length cap', () => {
		const events: GameEvent[] = [];
		for (let i = 0; i < 8; i++) events.push({ type: 'Moved', player: 0, by: 0, from: 0, to: 3 });
		const t = full(events);
		expect(t.length).toBeLessThanOrEqual(MAX_LENGTH + 50);
		expect(t.length).toBeGreaterThan(0);
	});
});

describe('compress', () => {
	it('leaves short sequences alone and scales long ones, marks included', () => {
		const banner: BannerCue = {
			id: 1, kind: 'banner', at: 0, dur: 10000, tone: 'epidemic', title: 't', detail: null, color: null,
			steps: ['a'], marks: [5000]
		};
		const cues: Cue[] = [{ ...banner, marks: [5000] }];
		expect(compress(cues)).toBeCloseTo(MAX_LENGTH / 10000);
		expect(cues[0].dur).toBe(MAX_LENGTH);
		expect((cues[0] as BannerCue).marks[0]).toBe(3500);
		expect(compress([{ ...banner, dur: 1000 }])).toBe(1);
		const huge: Cue[] = [{ ...banner, dur: 100000 }];
		expect(compress(huge)).toBe(MIN_SCALE);
	});
});

describe('buildTimeline (reduced motion)', () => {
	it('emits only banners and the counter, all at once', () => {
		const t = reduced(
			[
				{ type: 'Moved', player: 0, by: 0, from: 0, to: 3 },
				{ type: 'InfectionCardDrawn', city: 0 },
				{ type: 'EpidemicDrawn', player: 0 },
				{ type: 'EpidemicIncrease', infection_rate: 3 },
				{ type: 'EpidemicInfect', city: 3 },
				{ type: 'Outbreak', city: 3, color: 'Black' },
				{ type: 'EpidemicIntensify' },
				{ type: 'CureDiscovered', player: 0, color: 'Red', cards: [] }
			],
			makeView({ outbreaks: 1 })
		);
		for (const cue of t.cues) {
			expect(cue.at).toBe(0);
			expect(['banner', 'counter']).toContain(cue.kind);
		}
		expect(kinds(t.cues, 'banner')).toHaveLength(2);
		expect(kinds(t.cues, 'counter')).toHaveLength(1);
		expect((kinds(t.cues, 'banner')[0] as BannerCue).marks).toEqual([0, 0, 0]);
	});

	it('leaves the end screen to announce the result', () => {
		expect(reduced([{ type: 'Won' }, { type: 'Lost', reason: 'OutbreaksReached8' }]).cues).toHaveLength(0);
	});

	it('plays nothing for plain actions', () => {
		const t = reduced([
			{ type: 'Moved', player: 0, by: 0, from: 0, to: 1 },
			{ type: 'StationBuilt', city: 1, removed_from: null }
		]);
		expect(t.cues).toHaveLength(0);
		expect(t.length).toBe(0);
	});
});
