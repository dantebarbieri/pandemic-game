import { describe, expect, it } from 'vitest';
import { BOT_NAMES, fillSeatNames } from '../bot-names';

describe('fillSeatNames', () => {
	it('gives bots of the same type distinct names', () => {
		expect(fillSeatNames(['Ann'], [null, 'planner', 'planner', 'planner'], 4)).toEqual(['Ann', 'Mia', 'Leo', 'Zoe']);
	});

	it('avoids typed names in any seat, ignoring case', () => {
		expect(fillSeatNames(['', '', 'mia', ' LEO '], ['heuristic', 'rollout', null, 'planner'], 4)).toEqual([
			'Zoe',
			'Max',
			'mia',
			'LEO'
		]);
	});

	it('keeps default names for people and ignores seats that are not in the game', () => {
		expect(fillSeatNames(['', '', 'Mia'], [null, 'heuristic', null], 2)).toEqual(['Player 1', 'Mia']);
	});

	it('keeps the names of a saved game, old ones included', () => {
		const saved = ['Ann', 'Heuristic bot 2', 'Zoe'];
		expect(fillSeatNames(saved, [null, 'heuristic', 'planner'], 3)).toEqual(saved);
	});

	it('numbers names once the list is used up', () => {
		const bots = Array.from({ length: BOT_NAMES.length + 1 }, () => 'heuristic');
		expect(fillSeatNames([], bots, bots.length)).toEqual([...BOT_NAMES, 'Mia 2']);
	});
});
