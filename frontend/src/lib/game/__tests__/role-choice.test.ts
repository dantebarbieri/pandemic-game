import { describe, expect, it } from 'vitest';
import { cleanRoles, missedPreference, roleChoiceNotice, toggleRole } from '../role-choice';
import type { PlayerSummary, PlayerView } from '#lib/play/types.ts';

const seat = (role: PlayerSummary['role'], role_preferences?: PlayerSummary['role_preferences']): PlayerSummary => ({
	role,
	location: 0,
	hand: [],
	hand_size: 0,
	stored_event: null,
	role_preferences
});

const view = (players: PlayerSummary[]) => ({ players }) as unknown as PlayerView;

describe('role-choice house rule helpers', () => {
	it('toggles roles in engine order without duplicates', () => {
		expect(toggleRole(['Scientist'], 'Medic')).toEqual(['Medic', 'Scientist']);
		expect(toggleRole(['Medic', 'Scientist'], 'Medic')).toEqual(['Scientist']);
		expect(cleanRoles(['Scientist', 'Nope', 'Medic', 'Medic'])).toEqual(['Medic', 'Scientist']);
	});

	it('flags only a dealt role outside a non-empty list', () => {
		expect(missedPreference(seat('Medic', ['Medic']))).toBe(false);
		expect(missedPreference(seat('Medic', []))).toBe(false);
		expect(missedPreference(seat('Medic'))).toBe(false);
		expect(missedPreference(seat('Medic', ['Scientist']))).toBe(true);
	});

	it('announces the deal only when the rule was used, naming who missed out', () => {
		expect(roleChoiceNotice(view([seat('Medic'), seat('Scientist')]), ['Ann', 'Bo'])).toBeNull();
		expect(roleChoiceNotice(view([seat('Medic', ['Medic']), seat('Scientist', [])]), ['Ann', 'Bo'])).toBe(
			'Roles dealt from everyone\u2019s marks. Ann: Medic, Bo: Scientist.'
		);
		const missed = roleChoiceNotice(view([seat('Medic', ['Medic']), seat('Scientist', ['Medic'])]), ['Ann', 'Bo']);
		expect(missed).toContain('Bo was dealt a role they did not mark');
	});
});
