import type { PlayerView, Waiting } from './types';
import type { OnlineSession, SessionRole } from './session';
import type { RoomLobbyState } from './ws-client';
import { roleName } from '#lib/game/info.ts';

/** The seat whose input the engine needs next (the first one for a multi-player window). */
export function awaitedSeat(waiting: Waiting): number | null {
	switch (waiting.type) {
		case 'Actions':
		case 'Respond':
		case 'Discard':
		case 'Forecast':
			return waiting.player;
		case 'Window':
			return waiting.players[0] ?? null;
		case 'Finished':
			return null;
	}
}

/** Every seat that can act right now. */
export function awaitedSeats(waiting: Waiting): number[] {
	if (waiting.type === 'Window') return [...waiting.players];
	const seat = awaitedSeat(waiting);
	return seat === null ? [] : [seat];
}

export function defaultSeatName(seat: number): string {
	return `Player ${seat + 1}`;
}

export function seatName(names: readonly string[], seat: number): string {
	const given = names[seat]?.trim();
	return given ? given : defaultSeatName(seat);
}

/** Whether the server would show this player the finished game's replay (docs/protocol.md, Replays). */
export function canWatchReplay(
	lobby: Pick<RoomLobbyState, 'replay_accounts_only'>,
	session: Pick<OnlineSession, 'account'>,
	role: SessionRole
): boolean {
	return !lobby.replay_accounts_only || (role === 'player' && session.account !== undefined);
}

/** "Alex (Medic)" style label; falls back gracefully before roles are known. */
export function seatLabel(names: readonly string[], seat: number, view: PlayerView | null): string {
	const role = view?.players[seat]?.role;
	const name = seatName(names, seat);
	return role ? `${name} (${roleName(role)})` : name;
}

/** One sentence describing what the table is waiting for. */
export function waitingText(view: PlayerView, names: readonly string[]): string {
	const w = view.waiting;
	const who = (seat: number) => seatName(names, seat);
	switch (w.type) {
		case 'Actions':
			return `${who(w.player)} is taking actions (${view.actions_left} left).`;
		case 'Respond':
			return `${who(w.player)} must answer ${who(w.requester)}\u2019s request.`;
		case 'Discard':
			return `${who(w.player)} must discard down to seven cards.`;
		case 'Window': {
			const list = w.players.map(who).join(', ');
			return w.kind === 'EpidemicIntensify'
				? `Resilient Population window: ${list} may play it or pass.`
				: `Before infection: ${list} may play an event or pass.`;
		}
		case 'Forecast':
			return `${who(w.player)} is reordering the Forecast cards.`;
		case 'Finished':
			return w.outcome === 'Won' ? 'The game is won.' : 'The game is lost.';
	}
}
