import { accounts } from './accounts.svelte.ts';
import { appendBatch, type LogBatch } from '#lib/game/log.ts';
import { loadMap, loadWasm } from '#lib/wasm.ts';
import type { SeatBot } from './bot-info.svelte.ts';
import type { GameSource } from './controller';
import { ApiError, DEFAULT_SERVER_URL, roomInfo, seatExists, wsUrl } from './rest-client';
import { clearSession, forgetSeat, rememberSeat, saveSession, type OnlineSession } from './session';
import { defaultSeatName } from './seating';
import { connectivity } from './connectivity.svelte.ts';
import { toasts } from './toasts.svelte.ts';
import type { Difficulty, GameEvent, MapCity, PlayerAction, PlayerView, Role } from './types';
import { roleChoiceNotice } from '#lib/game/role-choice.ts';
import {
	CLOSE_LEFT,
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
	/** The same seat was opened in another tab or window, which now holds the connection. */
	replaced = $state(false);
	/** The seat belongs to an account that is not signed in; it is kept until it is. */
	signIn = $state(false);
	/** The server said it is restarting for an update; cleared once reconnected. */
	restarting = $state(false);
	session: OnlineSession;
	/** The seat from a party link is gone (released while away); go through the link again. */
	onseatgone: ((party: string) => void) | null = null;

	/** Revision of the newest game state received; `null` until one arrives. */
	#rev: number | null = null;
	#ws: RoomWsClient | null = null;
	#batchId = 0;
	#startAfterLobby = false;
	/** Where a signed-in socket was seated, until the lobby state gives the name of that seat. */
	#welcome: { player_index?: number; spectator_index?: number } | null = null;
	/** The last message sent, resent once the server lifts a brief update pause. */
	#lastSent: ClientMessage | null = null;
	#pauseRetry: ReturnType<typeof setTimeout> | null = null;
	#baseUrl: string;
	#checkingSeat = false;
	#onVisible = () => {
		if (document.visibilityState !== 'visible') return;
		this.#ws?.reconnectNow();
		// The socket may look open for a while after the phone slept.
		void this.#checkPartySeat();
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

	/** The bot playing each engine seat, `null` for a human. */
	get seatBots(): (SeatBot | null)[] {
		const bots: (SeatBot | null)[] = Array.from({ length: this.view?.players.length ?? 0 }, () => null);
		for (const p of this.lobby?.players ?? []) {
			if (!p.bot || p.player_id === null || p.player_id >= bots.length) continue;
			bots[p.player_id] = { strategy: p.bot, standIn: p.bot_takeover === true };
		}
		return bots;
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
		// Late callbacks from a client that was already disposed (e.g. its socket closing after a
		// `Replaced`) must not touch the state of the connection that took over.
		const account = this.session.account;
		const ws: RoomWsClient = new RoomWsClient({
			url: wsUrl(this.#baseUrl, this.session.code, this.session.token),
			hello: account ? (renew) => accounts.tokenOf(account, renew) : undefined,
			onSignIn: () => {
				if (this.#ws !== ws) return;
				this.signIn = true;
				this.status = 'reconnecting';
				this.disconnect();
			},
			onMessage: (msg) => {
				if (this.#ws === ws) this.#onMessage(msg);
			},
			onStatusChange: (s, attempt) => {
				if (this.#ws === ws) this.#onStatus(s, attempt);
			}
		});
		this.#ws = ws;
		ws.connect();
		if (typeof document !== 'undefined') {
			document.addEventListener('visibilitychange', this.#onVisible);
		}
		if (typeof window !== 'undefined') window.addEventListener('online', this.#onOnline);
	}

	disconnect(closeCode?: number) {
		if (this.#pauseRetry) clearTimeout(this.#pauseRetry);
		this.#pauseRetry = null;
		this.#ws?.dispose(closeCode);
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
		this.#lastSent = msg;
		if (!this.connected || !this.#ws?.send(msg)) {
			toasts.error('Not connected to the room. Nothing was sent; try again once it reconnects.');
		}
	}

	#onStatus(status: WsStatus, attempt: number) {
		if (this.ended || this.replaced) return;
		if (status === 'open') {
			this.status = 'open';
			this.restarting = false;
		} else if (status === 'connecting') {
			this.status = attempt > 0 ? 'reconnecting' : 'connecting';
		} else if (status === 'closed') {
			this.status = 'reconnecting';
			// While the server restarts it is simply down; the room comes back with it.
			if (this.session.party) void this.#checkPartySeat();
			else if (!this.restarting) void this.#checkRoomExists();
		}
	}

	/** A closed socket may mean the room is gone (server restart or timeout): stop retrying then. */
	async #checkRoomExists() {
		try {
			await roomInfo(this.session.code, this.#baseUrl);
		} catch (e) {
			if (e instanceof ApiError && e.status === 404) {
				this.#end('This room no longer exists. Rooms expire when idle, and only games in progress survive a server update.');
			}
		}
	}

	async #checkPartySeat() {
		const { party, code, token, account } = this.session;
		if (!party || this.#checkingSeat) return;
		this.#checkingSeat = true;
		try {
			const held = account ? await accounts.holds(code, account) : await seatExists(code, token, this.#baseUrl);
			if (held || !this.#ws) return;
			this.disconnect();
			this.onseatgone?.(party);
		} catch {
			// The server cannot be reached: the next reconnect attempt asks again.
		} finally {
			this.#checkingSeat = false;
		}
	}

	#end(reason: string) {
		if (this.ended) return;
		this.ended = reason;
		this.status = 'ended';
		clearSession();
		forgetSeat(this.session.code);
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
				if (this.#welcome) {
					const { player_index, spectator_index } = this.#welcome;
					const mine =
						msg.state.players.find((p) => p.slot === player_index) ??
						msg.state.spectators.find((s) => s.idx === spectator_index);
					// An account can come back under another name than it typed here.
					if (mine) this.session = { ...this.session, name: mine.name, unconfirmed: true };
					this.#welcome = null;
				}
				const me = this.me;
				if (me.role !== this.session.role || me.index !== this.session.index || this.session.unconfirmed) {
					this.session = { ...this.session, role: me.role, index: me.index, unconfirmed: undefined };
					saveSession(this.session);
				}
				// The token was accepted, so this device can offer the seat to a later tab.
				rememberSeat(this.session);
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
			case 'Welcome':
				this.#welcome = msg;
				break;
			case 'GameState':
				this.view = msg.state;
				this.#rev = msg.rev;
				break;
			case 'GameStarted':
				this.view = msg.state;
				this.#rev = msg.rev;
				this.batches = [];
				this.#pushBatch(null, msg.events);
				{
					const notice = roleChoiceNotice(msg.state, this.names);
					if (notice) toasts.info(notice);
				}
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
			case 'Replaced':
				// Stop for good: reconnecting here would take the seat back and the tabs would fight.
				this.replaced = true;
				clearSession();
				this.disconnect();
				break;
			case 'Restarting':
				// The socket closes next; the client reconnects with the same token and the game resumes.
				this.restarting = true;
				break;
			case 'Kicked':
				this.#end(`You were removed from the room${msg.reason ? `: ${msg.reason}` : '.'}`);
				break;
			case 'Error':
				if (msg.code === 'paused') {
					// The server holds writes for a few seconds while it updates; nothing was applied.
					const retry = this.#lastSent;
					if (retry && !this.#pauseRetry) {
						toasts.info('The server is updating. Sending that again in a moment.');
						this.#pauseRetry = setTimeout(() => {
							this.#pauseRetry = null;
							this.#send(retry.type === 'Action' ? { ...retry, rev: this.#rev ?? retry.rev } : retry);
						}, msg.retry_after_ms ?? 1000);
					}
					break;
				}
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

	/** Turn the role-choice house rule on or off (host, casual lobby). */
	setRoleChoice(enabled: boolean) {
		this.#send({ type: 'SetRoleChoice', enabled });
	}

	/** Mark the roles this player would accept (empty: any). */
	setRolePreferences(roles: Role[]) {
		this.#send({ type: 'SetRolePreferences', roles });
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

	/** Seat a bot (host, lobby). */
	addBot(strategy?: string, slot?: number) {
		this.#send({ type: 'AddBot', strategy, slot });
	}

	/** Let a bot play an away player's seat until they come back (host, in game). */
	handToBot(slot: number) {
		this.#send({ type: 'HandToBot', slot });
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

	/** The account that holds the seat is signed in again. */
	signedIn() {
		if (!this.signIn) return;
		this.signIn = false;
		this.status = 'connecting';
		this.connect();
	}

	/** Take the seat back from the other tab or window (which is then told it was replaced). */
	useHere() {
		if (this.ended) return;
		this.replaced = false;
		this.status = 'connecting';
		saveSession(this.session);
		this.connect();
	}

	/** Stop this tab's connection; `forget` also drops the seat remembered on this device. */
	leave(forget = true) {
		clearSession();
		if (forget) forgetSeat(this.session.code);
		this.disconnect(forget ? CLOSE_LEFT : undefined);
	}
}
