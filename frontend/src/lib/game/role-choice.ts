// Role-choice house rule: helpers shared by the lobby, local setup and the game-start notice.

import { roleName } from '#lib/game/info.ts';
import { seatName } from '#lib/play/seating.ts';
import { ROLES, type PlayerSummary, type PlayerView, type Role } from '#lib/play/types.ts';

/** Add or remove `role`, keeping the list in the engine's role order without duplicates. */
export function toggleRole(list: readonly Role[], role: Role): Role[] {
	const on = !list.includes(role);
	return ROLES.filter((r) => (r === role ? on : list.includes(r)));
}

/** Keep only known roles, in order, without duplicates. */
export function cleanRoles(v: unknown): Role[] {
	if (!Array.isArray(v)) return [];
	return ROLES.filter((r) => v.includes(r));
}

/** The player marked roles, and the dealt one is not among them. */
export function missedPreference(p: PlayerSummary): boolean {
	const prefs = p.role_preferences ?? [];
	return prefs.length > 0 && !prefs.includes(p.role);
}

/** Short summary of marked roles: "Any role" when none are marked. */
export function marksText(list: readonly Role[]): string {
	return list.length === 0 ? 'Any role' : list.map(roleName).join(', ');
}

/**
 * The game-start notice when the role-choice rule was used: who got which role, and who did not
 * get one they marked. `null` for a game dealt without the rule.
 */
export function roleChoiceNotice(view: PlayerView, names: readonly string[]): string | null {
	if (!view.players.some((p) => p.role_preferences !== undefined)) return null;
	const dealt = view.players.map((p, i) => `${seatName(names, i)}: ${roleName(p.role)}`).join(', ');
	const missed = view.players.flatMap((p, i) => (missedPreference(p) ? [seatName(names, i)] : []));
	if (missed.length === 0) return `Roles dealt from everyone\u2019s marks. ${dealt}.`;
	const who = missed.length === 1 ? missed[0] : `${missed.slice(0, -1).join(', ')} and ${missed[missed.length - 1]}`;
	const verb = missed.length === 1 ? 'was' : 'were';
	return `Roles dealt: ${dealt}. ${who} ${verb} dealt a role they did not mark, because the marks overlapped.`;
}
