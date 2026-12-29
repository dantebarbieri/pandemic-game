// Party links (`/party/<id>`): one room per link, see "Party links" in docs/protocol.md.
import { ApiError, openParty, roomInfo, seatExists, spectateRoom } from './rest-client';
import { cleanName, clearSession, forgetSeat, loadSession, partySeats, type OnlineSession } from './session';

/** The name suggested by the link itself (`#name=Mom`). */
export function nameFromHash(hash: string): string {
	return cleanName(new URLSearchParams(hash.replace(/^#/, '')).get('name') ?? '');
}

/** A seat this browser still holds in the party's room; seats the server let go are forgotten. */
export async function heldPartySeat(party: string): Promise<OnlineSession | null> {
	for (const seat of partySeats(party)) {
		if (await seatExists(seat.code, seat.token)) return seat;
		forgetSeat(seat.code);
		if (loadSession()?.code === seat.code) clearSession();
	}
	return null;
}

export async function joinParty(party: string, name: string, auth?: string): Promise<OnlineSession> {
	const res = await openParty(party, { player_name: name }, undefined, auth);
	return { code: res.room_code, token: res.session_token, role: 'player', index: res.player_index, name, party, unconfirmed: true };
}

export async function watchParty(party: string, code: string, name: string, auth?: string): Promise<OnlineSession> {
	const res = await spectateRoom(code, { player_name: name }, undefined, auth);
	return { code, token: res.session_token, role: 'spectator', index: res.spectator_index, name, party, unconfirmed: true };
}

/** The room to offer for watching after a refused join: only when no seat can be had there. */
export async function watchableRoom(e: unknown): Promise<string | null> {
	if (!(e instanceof ApiError) || !e.roomCode) return null;
	try {
		const info = await roomInfo(e.roomCode);
		return info.phase !== 'lobby' || info.players_joined >= info.max_players ? e.roomCode : null;
	} catch {
		return null;
	}
}

export function partyErrorText(e: unknown): string {
	if (e instanceof ApiError && e.status >= 500) {
		return 'The game server is updating or not answering. Try again in a moment.';
	}
	const text = e instanceof Error ? e.message : String(e);
	return /[.!?]$/.test(text) ? text : `${text}.`;
}
