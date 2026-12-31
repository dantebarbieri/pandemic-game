// Typed wrapper for the room WebSocket. Message unions mirror docs/protocol.md.

import { SignInNeeded } from './session';
import type {
	Difficulty,
	GameEvent,
	Outcome,
	PlayerAction,
	PlayerId,
	PlayerView,
	Role
} from './types';

export interface LobbyPlayer {
	slot: number;
	/** Engine seat once a game exists, else `null`. */
	player_id: PlayerId | null;
	name: string;
	connected: boolean;
	disconnect_secs: number | null;
	/** Strategy id when a bot plays this seat. */
	bot?: string | null;
	/** A bot stands in for an away player until they reconnect. */
	bot_takeover?: boolean;
	/** Roles this player marked for the role-choice house rule (empty: any). */
	role_preferences?: Role[];
}

export interface LobbySpectator {
	idx: number;
	name: string;
	connected: boolean;
	disconnect_secs: number | null;
}

export type RoomPhase = 'lobby' | 'playing' | 'finished';

export interface RoomLobbyState {
	room_code: string;
	phase: RoomPhase;
	players: LobbyPlayer[];
	spectators: LobbySpectator[];
	min_players: number;
	max_players: number;
	difficulty: Difficulty;
	/** Slot of the host. */
	creator: number;
	idle_timeout_secs: number | null;
	last_outcome: Outcome | null;
	/** Reference for `GET /api/replays/{ref}` of the last finished game (servers with storage). */
	replay_ref?: string | null;
	/** That replay opens only for the players who had an account in the game. */
	replay_accounts_only?: boolean;
	/** Rated room: humans only. Seating a bot makes it casual for good. */
	rated?: boolean;
	/** Role-choice house rule (casual rooms only): roles are dealt from each player's marks. */
	role_choice?: boolean;
}

/** `StaleState`: the action was made against an older state, nothing was applied. */
/**
 * `paused`: the server is briefly holding writes for an update; resend after `retry_after_ms`.
 * `RatedNoUndo`: rated games cannot undo or reset.
 */
export type ServerErrorCode =
	| 'BadRequest'
	| 'NotHost'
	| 'StaleState'
	| 'StorageError'
	| 'paused'
	| 'RatedNoUndo'
	| 'RatedUnavailable';

export const STALE_STATE_TOAST = 'The board changed \u2014 check it and try again';

export type ClientMessage =
	| { type: 'SetDifficulty'; difficulty: Difficulty }
	| { type: 'SetRoleChoice'; enabled: boolean }
	| { type: 'SetRolePreferences'; roles: Role[] }
	| { type: 'TakeSlot'; slot: number }
	| { type: 'BecomeSpectator' }
	| { type: 'KickPlayer'; slot: number }
	| { type: 'KickSpectator'; idx: number }
	| { type: 'PromoteHost'; slot: number }
	| { type: 'AddBot'; slot?: number; strategy?: string }
	| { type: 'HandToBot'; slot: number }
	| { type: 'StartGame' }
	/** `rev` is the revision of the newest state the client has seen; the server rejects a stale one. */
	| { type: 'Action'; rev: number; action: PlayerAction }
	| { type: 'PlayAgain' }
	| { type: 'ReturnToLobby' }
	| { type: 'Ping' };

export type ServerMessage =
	| { type: 'RoomState'; state: RoomLobbyState }
	| { type: 'GameState'; rev: number; state: PlayerView }
	| { type: 'GameStarted'; rev: number; events: GameEvent[]; state: PlayerView }
	| {
			type: 'ActionApplied';
			rev: number;
			player: PlayerId;
			action: PlayerAction;
			events: GameEvent[];
			state: PlayerView;
	  }
	| { type: 'PlayerJoined'; player_index: number; name: string }
	| { type: 'PlayerLeft'; player_index: number }
	| { type: 'PlayerReconnected'; player_index: number }
	| { type: 'Kicked'; reason: string }
	| { type: 'Replaced' }
	/** The server is restarting for an update; reconnect with the same token. */
	| { type: 'Restarting'; reason: string }
	| { type: 'Error'; code: ServerErrorCode | (string & {}); message: string; retry_after_ms?: number }
	/** Reply to a `Hello` sign-in on a socket opened without a room token. */
	| { type: 'Welcome'; player_index?: number; spectator_index?: number }
	| { type: 'Pong' };

export type WsStatus = 'connecting' | 'open' | 'closed' | 'error';

export interface WsClientOptions {
	url: string;
	onMessage: (msg: ServerMessage) => void;
	onStatusChange?: (status: WsStatus, attempt: number) => void;
	/** For an account's seat: a game token to open the socket with. `renew` asks for a fresh one. */
	hello?: (renew: boolean) => Promise<string>;
	/** The seat's account is not signed in; the client has stopped. */
	onSignIn?: () => void;
	/** Ms between `Ping` frames. Set to 0 to disable. */
	heartbeatMs?: number;
}

/** A connection that lasted this long counts as healthy and resets the reconnect backoff. */
const STABLE_MS = 10_000;

/** Reconnect delay: 2 s, 4 s, 8 s, 16 s, 30 s (capped). */
export function backoffMs(attempt: number): number {
	return Math.min(1000 * 2 ** Math.min(Math.max(attempt, 1), 5), 30_000);
}

/** Parse one frame; returns `null` for anything that is not a typed message object. */
export function parseServerMessage(raw: string): ServerMessage | null {
	try {
		const value: unknown = JSON.parse(raw);
		if (value && typeof value === 'object' && typeof (value as { type?: unknown }).type === 'string') {
			return value as ServerMessage;
		}
	} catch {
		// fall through
	}
	return null;
}

/** WebSocket with exponential-backoff reconnect and a heartbeat. */
/** Close code for a deliberate Leave: frees a party-lobby seat at once (docs/protocol.md). */
export const CLOSE_LEFT = 4000;
/** Close code for a `Hello` that failed, or an account that signed out since. */
const CLOSE_SIGN_IN = 4401;

export class RoomWsClient {
	#url: string;
	#sock: WebSocket | null = null;
	#onMessage: (msg: ServerMessage) => void;
	#onStatus: ((s: WsStatus, attempt: number) => void) | undefined;
	#heartbeatMs: number;
	#heartbeat: ReturnType<typeof setInterval> | null = null;
	#retry: ReturnType<typeof setTimeout> | null = null;
	#attempt = 0;
	#hello: ((renew: boolean) => Promise<string>) | undefined;
	#onSignIn: (() => void) | undefined;
	/** The last token was refused: ask for a fresh one, once. */
	#renew = false;
	#dialing = false;
	#disposed = false;

	constructor(opts: WsClientOptions) {
		this.#url = opts.url;
		this.#onMessage = opts.onMessage;
		this.#onStatus = opts.onStatusChange;
		this.#hello = opts.hello;
		this.#onSignIn = opts.onSignIn;
		this.#heartbeatMs = opts.heartbeatMs ?? 15_000;
	}

	connect() {
		if (this.#disposed) return;
		this.#onStatus?.('connecting', this.#attempt);
		if (!this.#hello) return this.#open();
		this.#dialing = true;
		this.#hello(this.#renew)
			.finally(() => (this.#dialing = false))
			.then(
				(token) => this.#open(token),
				(e: unknown) => {
					if (this.#disposed) return;
					if (e instanceof SignInNeeded) return this.#signIn();
					this.#onStatus?.('closed', this.#attempt);
					this.#scheduleReconnect();
				}
			);
	}

	#signIn() {
		this.dispose();
		this.#onSignIn?.();
	}

	#open(token?: string) {
		if (this.#disposed) return;
		let sock: WebSocket;
		try {
			sock = new WebSocket(this.#url);
		} catch {
			this.#onStatus?.('error', this.#attempt);
			this.#scheduleReconnect();
			return;
		}
		this.#sock = sock;
		let openedAt = 0;
		const ready = () => {
			openedAt = Date.now();
			this.#onStatus?.('open', 0);
			this.#startHeartbeat();
		};
		sock.onopen = () => {
			if (token === undefined) ready();
			else sock.send(JSON.stringify({ type: 'Hello', token }));
		};
		sock.onmessage = (ev) => {
			const msg = parseServerMessage(String(ev.data));
			if (msg?.type === 'Welcome') {
				this.#renew = false;
				ready();
			}
			// A refused `Hello` is answered with an error and then CLOSE_SIGN_IN, handled below.
			if (msg?.type === 'Error' && token !== undefined && openedAt === 0) return;
			if (msg) this.#onMessage(msg);
			else console.warn('[ws] ignoring malformed frame');
		};
		sock.onerror = () => this.#onStatus?.('error', this.#attempt);
		sock.onclose = (ev) => {
			this.#stopHeartbeat();
			if (this.#sock === sock) this.#sock = null;
			if (this.#hello && ev.code === CLOSE_SIGN_IN && !this.#disposed) {
				if (this.#renew) return this.#signIn();
				this.#renew = true;
				return this.connect();
			}
			// Only a connection that held for a while resets the backoff, so two tabs sharing one
			// session (the server keeps only the newest socket) slow down instead of fighting.
			if (openedAt > 0 && Date.now() - openedAt >= STABLE_MS) this.#attempt = 0;
			this.#onStatus?.('closed', this.#attempt);
			this.#scheduleReconnect();
		};
	}

	/** Returns whether the frame was handed to an open socket. */
	send(msg: ClientMessage): boolean {
		if (this.#sock && this.#sock.readyState === WebSocket.OPEN) {
			this.#sock.send(JSON.stringify(msg));
			return true;
		}
		return false;
	}

	/** Skip the pending backoff and reconnect right now (e.g. the tab became visible). */
	reconnectNow() {
		if (this.#disposed || this.#sock || this.#dialing) return;
		if (this.#retry) clearTimeout(this.#retry);
		this.#retry = null;
		this.connect();
	}

	dispose(closeCode?: number) {
		this.#disposed = true;
		this.#stopHeartbeat();
		if (this.#retry) clearTimeout(this.#retry);
		this.#retry = null;
		const sock = this.#sock;
		this.#sock = null;
		sock?.close(closeCode);
	}

	#scheduleReconnect() {
		if (this.#disposed || this.#retry) return;
		this.#attempt++;
		this.#retry = setTimeout(() => {
			this.#retry = null;
			this.connect();
		}, backoffMs(this.#attempt));
	}

	#startHeartbeat() {
		this.#stopHeartbeat();
		if (this.#heartbeatMs <= 0) return;
		this.#heartbeat = setInterval(() => {
			this.send({ type: 'Ping' });
		}, this.#heartbeatMs);
	}

	#stopHeartbeat() {
		if (this.#heartbeat) {
			clearInterval(this.#heartbeat);
			this.#heartbeat = null;
		}
	}
}
