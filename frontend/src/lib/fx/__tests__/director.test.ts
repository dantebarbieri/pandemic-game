import { describe, expect, it } from 'vitest';
import { Director } from '../director';
import type { Cue, Timeline } from '../types';

let id = 0;
const wash = (at: number, dur: number): Cue => ({ id: ++id, kind: 'wash', at, dur, tone: 'epidemic' });
const timeline = (cues: Cue[], important = false): Timeline => ({
	cues,
	length: cues.reduce((m, c) => Math.max(m, c.at + c.dur), 0),
	important
});

describe('Director', () => {
	it('plays a sequence through pending, active and done', () => {
		const d = new Director();
		const a = wash(0, 100);
		const b = wash(200, 100);
		d.enqueue({}, timeline([a, b]), 1000);
		expect(d.snapshot(1000)).toEqual({ pending: [b], active: [a] });
		expect(d.nextWake(1000)).toBe(100);
		expect(d.snapshot(1150)).toEqual({ pending: [b], active: [] });
		expect(d.nextWake(1150)).toBe(50);
		expect(d.snapshot(1250)).toEqual({ pending: [], active: [b] });
		d.advance(1300);
		expect(d.idle).toBe(true);
		expect(d.nextWake(1300)).toBeNull();
	});

	it('runs sequences one after another and counts the queued ones as pending', () => {
		const d = new Director();
		const first = wash(0, 100);
		const second = wash(0, 100);
		d.enqueue({}, timeline([first]), 0);
		d.enqueue({}, timeline([second]), 10);
		expect(d.snapshot(50)).toEqual({ pending: [second], active: [first] });
		d.advance(100);
		expect(d.snapshot(100)).toEqual({ pending: [], active: [second] });
		d.advance(200);
		expect(d.idle).toBe(true);
	});

	it('accepts a batch once and ignores empty timelines', () => {
		const d = new Director();
		const key = {};
		expect(d.enqueue(key, timeline([wash(0, 50)]), 0)).toBe(true);
		expect(d.enqueue(key, timeline([wash(0, 50)]), 5)).toBe(false);
		expect(d.enqueue({}, timeline([]), 5)).toBe(false);
		expect(d.size).toBe(1);
		const seen = {};
		d.markSeen(seen);
		expect(d.enqueue(seen, timeline([wash(0, 50)]), 5)).toBe(false);
	});

	it('skips everything at once', () => {
		const d = new Director();
		d.enqueue({}, timeline([wash(0, 500)]), 0);
		d.enqueue({}, timeline([wash(0, 500)]), 1);
		d.skip();
		expect(d.idle).toBe(true);
		expect(d.snapshot(2)).toEqual({ pending: [], active: [] });
	});

	it('drops the oldest waiting sequences when too many pile up, keeping important ones', () => {
		const d = new Director(2);
		const running = wash(0, 1000);
		const finale = wash(0, 1000);
		d.enqueue({}, timeline([running]), 0);
		d.enqueue({}, timeline([wash(0, 1000)]), 1);
		d.enqueue({}, timeline([finale], true), 2);
		d.enqueue({}, timeline([wash(0, 1000)]), 3);
		expect(d.size).toBe(2);
		const all = d.snapshot(10);
		expect(all.active).toEqual([running]);
		expect(all.pending).toEqual([finale]);
	});

	it('forgets seen batches on reset', () => {
		const d = new Director();
		const key = {};
		d.enqueue(key, timeline([wash(0, 50)]), 0);
		d.reset();
		expect(d.idle).toBe(true);
		expect(d.hasSeen(key)).toBe(false);
	});
});
