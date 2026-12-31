import { appendBatch, type LogBatch } from '#lib/game/log.ts';
import { roleChoiceNotice } from '#lib/game/role-choice.ts';
import { LocalEngine, loadMap, loadWasm, type WasmApi } from '#lib/wasm.ts';
import type { GameSource } from './controller';
import type { SeatBot } from './bot-info.svelte.ts';
import { fillSeatNames } from './bot-names.ts';
import { awaitedSeat } from './seating';
import {
	clearLocalSave,
	loadLocalSave,
	randomSeed,
	saveLocalSave,
	type LocalSetup
} from './session';
import { decideBotMove } from './bot-thinker.ts';
import { toasts } from './toasts.svelte.ts';
import type { GameEvent, MapCity, PlayerAction, PlayerView } from './types';
import type { ReplayBundle } from '#lib/replay/bundle.ts';
import { pickHumanSeat, type LocalSubmission } from './local-history.ts';

/** Pause before each bot action so people can follow along. */
export const LOCAL_BOT_DELAY_MS = 700;

export type LocalPhase = 'loading' | 'setup' | 'playing' | 'failed';

/** Pass-and-play on one device, running the rules engine in WASM. */
export class LocalController implements GameSource {
	phase = $state<LocalPhase>('loading');
	failure = $state<string | null>(null);
	cities = $state.raw<MapCity[]>([]);
	view = $state.raw<PlayerView | null>(null);
	names = $state.raw<string[]>([]);
	batches = $state.raw<LogBatch[]>([]);
	lastEvents = $state.raw<GameEvent[]>([]);
	/** Seat whose controls are on screen; `null` once the game is over. Every hand is public. */
	viewSeat = $state<number | null>(null);
	restored = $state(false);
	/** Shown on the setup screen when an old save had to be thrown away. */
	notice = $state<string | null>(null);
	/** Bot strategy per seat, `null` for a human. */
	bots = $state.raw<(string | null)[]>([]);
	/** The bot seat currently thinking, if any. */
	thinking = $state<number | null>(null);

	#wasm: WasmApi | null = null;
	#engine: LocalEngine | null = null;
	#setup: LocalSetup | null = null;
	#batchId = 0;
	#botTimer: ReturnType<typeof setTimeout> | null = null;
	/** A bot move is being chosen in the worker. */
	#botBusy = false;
	/** Bumped on every new game so a stale timer cannot act on it. */
	#generation = 0;
	#clientGameId = '';
	#startedAt: string | undefined;
	#reported = false;
	/** The person-controlled seat whose move was made last in this tab. */
	#lastHumanSeat: number | null = null;
	/** Called once when a game with exactly one person's seat ends (for its history). */
	onfinish: ((submission: LocalSubmission) => void) | null = null;

	get clientGameId(): string {
		return this.#clientGameId;
	}

	get setup(): LocalSetup | null {
		return this.#setup;
	}

	get seatCount(): number {
		return this.view?.players.length ?? 0;
	}

	/** The bot in each seat, `null` for a human. */
	get seatBots(): (SeatBot | null)[] {
		return this.bots.map((strategy) => (strategy ? { strategy } : null));
	}

	/** Seats a person plays (the seat switcher offers only these). */
	get humanSeats(): number[] {
		return Array.from({ length: this.seatCount }, (_, i) => i).filter((i) => !this.bots[i]);
	}

	/** Load the engine and offer to continue a saved game from this tab. */
	async init(): Promise<void> {
		try {
			this.#wasm = await loadWasm();
			this.cities = loadMap(this.#wasm);
		} catch (e) {
			this.failure = e instanceof Error ? e.message : String(e);
			this.phase = 'failed';
			return;
		}
		const save = loadLocalSave();
		if (save) {
			try {
				this.#engine = LocalEngine.fromHistory(this.#wasm, save.history);
				const first = this.#engine.view(null);
				this.names = fillSeatNames(save.names, save.bots, first.players.length);
				this.bots = this.#fillBots(save.bots, first.players.length);
				this.#setup = {
					players: first.players.length,
					difficulty: save.difficulty,
					names: [...save.names],
					bots: [...this.bots]
				};
				this.#clientGameId = save.clientGameId ?? crypto.randomUUID();
				this.#startedAt = save.startedAt;
				this.#reported = save.reported ?? false;
				this.restored = true;
				this.#generation++;
				this.#showNext(first);
				this.phase = 'playing';
				this.#checkFinished();
				this.#scheduleBot();
				return;
			} catch (e) {
				clearLocalSave();
				const why = e instanceof Error ? e.message : String(e);
				this.notice = `Your saved game could not be resumed and was cleared (${why}). Start a new game below.`;
				toasts.error(this.notice);
			}
		}
		this.phase = 'setup';
	}

	start(setup: LocalSetup) {
		if (!this.#wasm) return;
		try {
			this.#stopBots();
			this.#engine?.dispose();
			const engine = LocalEngine.create(this.#wasm, {
				players: setup.players,
				difficulty: setup.difficulty,
				seed: randomSeed(),
				role_preferences: setup.roleChoice
					? Array.from({ length: setup.players }, (_, i) => setup.rolePreferences?.[i] ?? [])
					: null
			});
			this.#engine = engine;
			this.#setup = setup;
			this.names = fillSeatNames(setup.names, setup.bots, setup.players);
			this.bots = this.#fillBots(setup.bots, setup.players);
			this.batches = [];
			this.#batchId = 0;
			this.#clientGameId = crypto.randomUUID();
			this.#startedAt = new Date().toISOString();
			this.#reported = false;
			this.#lastHumanSeat = null;
			const events = engine.startEvents();
			this.#pushBatch(null, events);
			this.restored = false;
			this.#persist();
			this.#showNext(engine.view(null));
			const notice = roleChoiceNotice(engine.view(null), this.names);
			if (notice) toasts.info(notice);
			this.phase = 'playing';
			this.#scheduleBot();
		} catch (e) {
			toasts.error(e instanceof Error ? e.message : String(e));
		}
	}

	submit(action: PlayerAction) {
		const engine = this.#engine;
		const seat = this.viewSeat;
		if (!engine || seat === null) return;
		const reply = engine.apply(seat, action);
		if (!reply.ok) {
			toasts.error(reply.error.message);
			return;
		}
		this.#lastHumanSeat = seat;
		this.#pushBatch(seat, reply.events);
		this.#checkFinished();
		this.#persist();
		this.#showNext(engine.view(null));
		this.#scheduleBot();
	}

	/** Look at the game as another seat (e.g. so they can play an event card). */
	switchSeat(seat: number) {
		if (seat === this.viewSeat || !this.#engine || this.bots[seat]) return;
		this.#showSeat(seat);
	}

	newGame() {
		if (this.#setup) this.start(this.#setup);
	}

	quit() {
		this.#stopBots();
		clearLocalSave();
		this.#engine?.dispose();
		this.#engine = null;
		this.view = null;
		this.batches = [];
		this.lastEvents = [];
		this.viewSeat = null;
		this.phase = 'setup';
	}

	/** Replay bundle of this game so far (bot annotations from this tab only). */
	replayBundle(): ReplayBundle | null {
		if (!this.#engine) return null;
		return this.#engine.replayBundle(this.names.map((name, i) => ({ name, bot: this.bots[i] ?? null })));
	}

	dispose() {
		this.#stopBots();
		this.#engine?.dispose();
		this.#engine = null;
	}

	#fillBots(given: readonly (string | null)[] | undefined, count: number): (string | null)[] {
		return Array.from({ length: count }, (_, i) => given?.[i] ?? null);
	}

	#isBot(): boolean[] {
		return this.bots.map((b) => b !== null);
	}

	/** Show the seat the engine waits on; while a bot plays, stay with a person's seat. */
	#showNext(view: PlayerView) {
		const want = awaitedSeat(view.waiting);
		if (want === null || !this.bots[want]) {
			this.#showSeat(want);
			return;
		}
		const keep = this.viewSeat !== null && !this.bots[this.viewSeat] ? this.viewSeat : null;
		this.#showSeat(keep ?? this.humanSeats[0] ?? null);
	}

	#stopBots() {
		this.#generation++;
		if (this.#botTimer !== null) clearTimeout(this.#botTimer);
		this.#botTimer = null;
		this.#botBusy = false;
		this.thinking = null;
	}

	/** If a bot seat is up, play its move after a short pause, then look again. */
	#scheduleBot() {
		const engine = this.#engine;
		const wasm = this.#wasm;
		if (!engine || !wasm || this.#botTimer !== null || this.#botBusy) return;
		const seat = engine.botToAct(this.#isBot());
		if (seat === null) {
			this.thinking = null;
			return;
		}
		this.thinking = seat;
		const gen = this.#generation;
		this.#botTimer = setTimeout(() => {
			this.#botTimer = null;
			if (gen !== this.#generation || engine !== this.#engine) return;
			if (engine.botToAct(this.#isBot()) !== seat) {
				this.#scheduleBot();
				return;
			}
			const revision = engine.revision();
			const stuck = (why: string) => {
				this.thinking = null;
				toasts.error(`The bot for ${this.names[seat]} is stuck: ${why}`);
			};
			this.#botBusy = true;
			decideBotMove(wasm, {
				history: engine.history(),
				seat,
				strategy: this.bots[seat] ?? 'heuristic',
				bots: this.#isBot()
			}).then(
				(decision) => {
					if (gen !== this.#generation || engine !== this.#engine) return;
					this.#botBusy = false;
					// Someone acted while the bot was thinking; look again.
					if (engine.revision() !== revision) {
						this.#scheduleBot();
						return;
					}
					const reply = engine.applyBot(seat, decision);
					if (!reply.ok) {
						stuck(reply.error.message);
						return;
					}
					this.#pushBatch(seat, reply.events);
					this.#checkFinished();
					this.#persist();
					this.#showNext(engine.view(null));
					this.#scheduleBot();
				},
				(e: unknown) => {
					if (gen !== this.#generation || engine !== this.#engine) return;
					this.#botBusy = false;
					stuck(e instanceof Error ? e.message : String(e));
				}
			);
		}, LOCAL_BOT_DELAY_MS);
	}

	#showSeat(seat: number | null) {
		this.viewSeat = seat;
		if (this.#engine) this.view = this.#engine.view(seat);
	}

	#pushBatch(actor: number | null, events: GameEvent[]) {
		this.lastEvents = events;
		this.batches = appendBatch(this.batches, { id: ++this.#batchId, actor, events });
	}

	/** Hand a just-finished game with at least one person-controlled seat to `onfinish`, once.
	 * Pandemic is co-op, so one person playing several roles is recorded too. */
	#checkFinished() {
		const engine = this.#engine;
		if (!engine || this.#reported || engine.view(null).outcome === null) return;
		this.#reported = true;
		this.#persist();
		const humanSeat = pickHumanSeat(this.bots, this.#lastHumanSeat);
		if (humanSeat === null || !this.onfinish) return;
		try {
			const bundle = this.replayBundle();
			this.onfinish({
				schema: 1,
				client_game_id: this.#clientGameId,
				rules_rev: bundle?.rules_rev ?? 0,
				engine_build: bundle?.engine_build ?? '',
				started_at: this.#startedAt ?? new Date().toISOString(),
				ended_at: new Date().toISOString(),
				human_seat: humanSeat,
				record: {
					history: JSON.parse(engine.history()) as unknown,
					seats: this.names.map((name, i) => ({ name, bot: this.bots[i] ?? null }))
				}
			});
		} catch (e) {
			console.warn('Could not queue the finished game for your history', e);
		}
	}

	#persist() {
		const engine = this.#engine;
		const setup = this.#setup;
		if (!engine || !setup) return;
		saveLocalSave({
			history: engine.history(),
			names: this.names as string[],
			difficulty: setup.difficulty,
			bots: [...this.bots],
			clientGameId: this.#clientGameId,
			...(this.#startedAt ? { startedAt: this.#startedAt } : {}),
			...(this.#reported ? { reported: true } : {})
		});
	}
}
