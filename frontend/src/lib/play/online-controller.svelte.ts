import { appendBatch, type LogBatch } from '#lib/game/log.ts';
import { loadMap, loadWasm } from '#lib/wasm.ts';
import type { GameSource } from './controller';
import { ApiError, DEFAULT_SERVER_URL, roomInfo, wsUrl } from './rest-client';
import { clearSession, saveSession, type OnlineSession } from './session';
import { defaultSeatName } from './seating';
import { connectivity } from './connectivity.svelte.ts';
import { toasts } from './toasts.svelte.ts';
import type { Difficulty, GameEvent, MapCity, PlayerAction, PlayerView } from './types';
import {
	RoomWsClient,
	STALE_STATE_TOAST,
	type ClientMessage,
	type RoomLobbyState,
	type ServerMessage,
	type WsStatus
} from './ws-client';

export type OnlineStatus = 'connecting' | 'open' | 'reconnecting' | 'ended';

/** One room connection: lobby state, the viewer's current game view and the event log. */
export class OnlineController implements GameSource {
	status = $state<OnlineStatus>('connecting');
	/** Static city table, read from the WASM bundle (the server does not send it). */
	cities = $state.raw<MapCity[]>([]);
	lobby = $state.raw<RoomLobbyState | null>(null);
	view = $state.raw<PlayerView | null>(null);
	batches = $state.raw<LogBatch[]>([]);
	lastEvents = $state.raw<GameEvent[]>([]);
	/** Why the session ended for good (kicked, room gone). */
	ended = $state<string | null>(null);
	session: OnlineSession;

	/** Revision of the newest game state received; `null` until one arrives. */
	#rev: number | null = null;
	#ws: RoomWsClient | null = null;
	#batchId = 0;
	#startAfterLobby = false;
	#baseUrl: string;
	#onVisible = () => {
		if (document.visibilityState === 'visible') this.#ws?.reconnectNow();
	};

	#onOnline = () => this.retryNow();

	constructor(session: OnlineSession, baseUrl: string = DEFAULT_SERVER_URL) {
		this.session = session;
		this.#baseUrl = baseUrl;
	}

	get code(): string {
		return this.session.code;
	}

	/**
	 * Who this connection is. The lobby state does not say, so it is matched by name (names
	 * are unique per room); the stored session is the fallback.
	 */
	get me(): { role: 'player' | 'spectator'; index: number } {
		const name = this.session.name;
		const player = this.lobby?.players.find((p) => p.name === name);
		if (player) return { role: 'player', index: player.slot };
		const spectator = this.lobby?.spectators.find((s) => s.name === name);
		if (spectator) return { role: 'spectator', index: spectator.idx };
		return { role: this.session.role, index: this.session.index };
	}

	get isSpectator(): boolean {
		return this.me.role === 'spectator';
	}

	/** Slot of the host. */
	get hostSlot(): number | null {
		return this.lobby?.creator ?? null;
	}

	get isHost(): boolean {
		const me = this.me;
		return me.role === 'player' && this.lobby?.creator === me.index;
	}

	/** Display name per engine seat, from the lobby's seat mapping. */
	get names(): string[] {
		const count = this.view?.players.length ?? 0;
		const names = Array.from({ length: count }, (_, i) => defaultSeatName(i));
		for (const p of this.lobby?.players ?? []) {
			if (p.player_id !== null && p.player_id < count) names[p.player_id] = p.name;
		}
		return names;
	}

	connect() {
		if (this.cities.length === 0) {
			loadWasm()
				.then((wasm) => {
					this.cities = loadMap(wasm);
				})
				.catch((e: unknown) => {
					toasts.error(`Could not load the map: ${e instanceof Error ? e.message : String(e)}`);
				});
		}
		this.#ws?.dispose();
		this.#ws = new RoomWsClient({
			url: wsUrl(this.#baseUrl, this.session.code, this.session.token),
			onMessage: (msg) => this.#onMessage(msg),
			onStatusChange: (s, attempt) => this.#onStatus(s, attempt)
		});
		this.#ws.connect();
		if (typeof document !== 'undefined') {
			document.addEventListener('visibilitychange', this.#onVisible);
		}
		if (typeof window !== 'undefined') window.addEventListener('online', this.#onOnline);
	}

	disconnect() {
		this.#ws?.dispose();
		this.#ws = null;
		if (typeof document !== 'undefined') {
			document.removeEventListener('visibilitychange', this.#onVisible);
		}
		if (typeof window !== 'undefined') window.removeEventListener('online', this.#onOnline);
	}

	/** True only while the socket is live and the browser does not report being offline. */
	get connected(): boolean {
		return this.status === 'open' && connectivity.online;
	}

	/** Skip the reconnect backoff and try again now. */
	retryNow() {
		this.#ws?.reconnectNow();
	}

	/** Actions are never queued: while disconnected they are refused, not buffered. */
	#send(msg: ClientMessage) {
		if (!this.connected || !this.#ws?.send(msg)) {
			toasts.error('Not connected to the room. Nothing was sent; try again once it reconnects.');
		}
	}

	#onStatus(status: WsStatus, attempt: number) {
		if (this.ended) return;
		if (status === 'open') {
			this.status = 'open';
		} else if (status === 'connecting') {
			this.status = attempt > 0 ? 'reconnecting' : 'connecting';
		} else if (status === 'closed') {
			this.status = 'reconnecting';
			void this.#checkRoomExists();
		}
	}

	/** A closed socket may mean the room is gone (server restart or timeout): stop retrying then. */
	async #checkRoomExists() {
		try {
			await roomInfo(this.session.code, this.#baseUrl);
		} catch (e) {
			if (e instanceof ApiError && e.status === 404) {
				this.#end('This room no longer exists. Rooms are kept in memory only and expire when idle.');
			}
		}
	}

	#end(reason: string) {
		if (this.ended) return;
		this.ended = reason;
		this.status = 'ended';
		clearSession();
		this.disconnect();
	}

	#pushBatch(actor: number | null, events: GameEvent[]) {
		this.lastEvents = events;
		this.batches = appendBatch(this.batches, { id: ++this.#batchId, actor, events });
	}

	#slotName(slot: number): string {
		return this.lobby?.players.find((p) => p.slot === slot)?.name ?? `Slot ${slot + 1}`;
	}

	#isMe(slot: number): boolean {
		const me = this.me;
		return me.role === 'player' && me.index === slot;
	}

	#onMessage(msg: ServerMessage) {
		switch (msg.type) {
			case 'RoomState': {
				this.lobby = msg.state;
				const me = this.me;
				if (me.role !== this.session.role || me.index !== this.session.index) {
					this.session = { ...this.session, role: me.role, index: me.index };
					saveSession(this.session);
				}
				if (msg.state.phase === 'lobby') {
					this.view = null;
					this.batches = [];
					this.lastEvents = [];
					if (this.#startAfterLobby) {
						this.#startAfterLobby = false;
						if (msg.state.players.length >= msg.state.min_players) this.#send({ type: 'StartGame' });
					}
				}
				break;
			}
			case 'GameState':
				this.view = msg.state;
				this.#rev = msg.rev;
				break;
			case 'GameStarted':
				this.view = msg.state;
				this.#rev = msg.rev;
				this.batches = [];
				this.#pushBatch(null, msg.events);
				break;
			case 'ActionApplied':
				this.view = msg.state;
				this.#rev = msg.rev;
				this.#pushBatch(msg.player, msg.events);
				break;
			case 'PlayerJoined':
				if (msg.name !== this.session.name) toasts.info(`${msg.name} joined the room.`);
				break;
			case 'PlayerLeft':
				toasts.info(`${this.#slotName(msg.player_index)} disconnected.`);
				break;
			case 'PlayerReconnected':
				// Also sent on a member's very first connection; only worth a toast mid-game.
				if (this.lobby && this.lobby.phase !== 'lobby' && !this.#isMe(msg.player_index)) {
					toasts.info(`${this.#slotName(msg.player_index)} is back.`);
				}
				break;
			case 'Kicked':
				this.#end(`You were removed from the room${msg.reason ? `: ${msg.reason}` : '.'}`);
				break;
			case 'Error':
				// The fresh GameState that follows a stale action resyncs the view and the revision.
				toasts.error(msg.code === 'StaleState' ? STALE_STATE_TOAST : msg.message || msg.code);
				break;
			case 'Pong':
				break;
		}
	}

	/** Every action carries the revision of the newest state this client has seen. */
	submit(action: PlayerAction) {
		if (this.#rev === null) {
			toasts.error('The game has not loaded yet. Try again in a moment.');
			return;
		}
		this.#send({ type: 'Action', rev: this.#rev, action });
	}

	setDifficulty(difficulty: Difficulty) {
		this.#send({ type: 'SetDifficulty', difficulty });
	}

	setOpenHands(openHands: boolean | null) {
		this.#send({ type: 'SetOpenHands', open_hands: openHands });
	}

	takeSlot(slot: number) {
		this.#send({ type: 'TakeSlot', slot });
	}

	becomeSpectator() {
		this.#send({ type: 'BecomeSpectator' });
	}

	kickPlayer(slot: number) {
		this.#send({ type: 'KickPlayer', slot });
	}

	kickSpectator(idx: number) {
		this.#send({ type: 'KickSpectator', idx });
	}

	promoteHost(slot: number) {
		this.#send({ type: 'PromoteHost', slot });
	}

	startGame() {
		this.#send({ type: 'StartGame' });
	}

	/** Rematch with the same seats: back to the lobby, then start straight away. */
	playAgain() {
		this.#startAfterLobby = true;
		this.#send({ type: 'PlayAgain' });
	}

	returnToLobby() {
		this.#startAfterLobby = false;
		this.#send({ type: 'ReturnToLobby' });
	}

	/** Leave deliberately: forget the session so a refresh does not rejoin. */
	leave() {
		clearSession();
		this.disconnect();
	}
}
