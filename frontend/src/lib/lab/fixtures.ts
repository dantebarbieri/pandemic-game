import type { RoomLobbyState } from '#lib/play/ws-client.ts';
import type { OnlineSession } from '#lib/play/session.ts';

/** The player the lab lobby is shown to; the first seat is the host. */
export const LAB_LOBBY_SESSION: OnlineSession = {
	code: 'QXRT',
	token: 'lab-token',
	role: 'player',
	index: 0,
	name: 'Ada'
};

/** A room in the lobby phase: three of six seats taken (one offline), one spectator. */
export const LAB_LOBBY: RoomLobbyState = {
	room_code: 'QXRT',
	phase: 'lobby',
	players: [
		{ slot: 0, player_id: null, name: 'Ada', connected: true, disconnect_secs: null },
		{ slot: 1, player_id: null, name: 'Ben', connected: true, disconnect_secs: null },
		{ slot: 3, player_id: null, name: 'Chen', connected: false, disconnect_secs: 42 }
	],
	spectators: [{ idx: 0, name: 'Dara', connected: true, disconnect_secs: null }],
	min_players: 2,
	max_players: 6,
	difficulty: 'Standard',
	open_hands: null,
	creator: 0,
	idle_timeout_secs: 3600,
	last_outcome: null
};
