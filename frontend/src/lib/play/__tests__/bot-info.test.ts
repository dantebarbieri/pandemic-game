import { describe, expect, it } from 'vitest';
import { seatBots, type ReplayBundle } from '#lib/replay/bundle.ts';
import { describeBot } from '../bot-names';

describe('describeBot', () => {
	it('has a label before the bot lists are here, also for an unknown bot', () => {
		expect(describeBot('planner')).toEqual({ label: 'Planner', title: 'Planner bot', how: '' });
		expect(describeBot('other').title).toBe('other bot');
	});

	it('keeps the first sentence of the description', () => {
		const how = (description: string) => describeBot('new', { strategy: 'new', label: 'Newcomer', description });
		expect(how('Tries things. Slowly.')).toEqual({ label: 'Newcomer', title: 'Newcomer bot', how: 'Tries things.' });
		expect(how('No period').how).toBe('No period');
	});
});

describe('seatBots', () => {
	const annotation = { candidates: [], note: '' };
	const bundle = {
		header: { seats: [{ seat: 0, display_name: 'Ann' }, { seat: 1, display_name: 'Mia', bot_strategy: 'planner' }] },
		steps: [{}, { actor_seat: 0 }, { actor_seat: 1, annotation }, { actor_seat: 0, annotation }, { actor_seat: 1 }, { actor_seat: 0 }]
	} as unknown as ReplayBundle;

	it('marks a person’s seat only while a bot stood in', () => {
		const ann = (step: number) => seatBots(bundle, step)[0];
		expect([0, 1, 2, 5].map(ann)).toEqual([null, null, null, null]);
		expect([3, 4].map(ann)).toEqual(Array(2).fill({ strategy: null, standIn: true }));
		expect(seatBots(bundle, 0)[1]).toEqual({ strategy: 'planner' });
	});
});
