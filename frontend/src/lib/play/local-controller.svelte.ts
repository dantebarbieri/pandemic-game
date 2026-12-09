import { appendBatch, type LogBatch } from '#lib/game/log.ts';
import { LocalEngine, loadMap, loadWasm, type WasmApi } from '#lib/wasm.ts';
import type { GameSource } from './controller';
import { awaitedSeat, defaultSeatName } from './seating';
import {
	clearLocalSave,
	loadLocalSave,
	randomSeed,
	saveLocalSave,
	type LocalSetup
} from './session';
import { toasts } from './toasts.svelte.ts';
import type { GameEvent, MapCity, PlayerAction, PlayerView } from './types';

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

	#wasm: WasmApi | null = null;
	#engine: LocalEngine | null = null;
	#setup: LocalSetup | null = null;
	#batchId = 0;

	get setup(): LocalSetup | null {
		return this.#setup;
	}

	get seatCount(): number {
		return this.view?.players.length ?? 0;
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
				this.names = this.#fillNames(save.names, first.players.length);
				this.#setup = {
					players: first.players.length,
					difficulty: save.difficulty,
					names: [...save.names]
				};
				this.restored = true;
				this.#showSeat(awaitedSeat(first.waiting));
				this.phase = 'playing';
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
			this.#engine?.dispose();
			const engine = LocalEngine.create(this.#wasm, {
				players: setup.players,
				difficulty: setup.difficulty,
				seed: randomSeed()
			});
			this.#engine = engine;
			this.#setup = setup;
			this.names = this.#fillNames(setup.names, setup.players);
			this.batches = [];
			this.#batchId = 0;
			const events = engine.startEvents();
			this.#pushBatch(null, events);
			this.restored = false;
			this.#persist();
			const first = engine.view(null);
			this.#showSeat(awaitedSeat(first.waiting));
			this.phase = 'playing';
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
		this.#pushBatch(seat, reply.events);
		this.#persist();
		const next = engine.view(null);
		this.#showSeat(awaitedSeat(next.waiting));
	}

	/** Look at the game as another seat (e.g. so they can play an event card). */
	switchSeat(seat: number) {
		if (seat === this.viewSeat || !this.#engine) return;
		this.#showSeat(seat);
	}

	newGame() {
		if (this.#setup) this.start(this.#setup);
	}

	quit() {
		clearLocalSave();
		this.#engine?.dispose();
		this.#engine = null;
		this.view = null;
		this.batches = [];
		this.lastEvents = [];
		this.viewSeat = null;
		this.phase = 'setup';
	}

	dispose() {
		this.#engine?.dispose();
		this.#engine = null;
	}

	#fillNames(given: readonly string[], count: number): string[] {
		return Array.from({ length: count }, (_, i) => given[i]?.trim() || defaultSeatName(i));
	}

	#showSeat(seat: number | null) {
		this.viewSeat = seat;
		if (this.#engine) this.view = this.#engine.view(seat);
	}

	#pushBatch(actor: number | null, events: GameEvent[]) {
		this.lastEvents = events;
		this.batches = appendBatch(this.batches, { id: ++this.#batchId, actor, events });
	}

	#persist() {
		const engine = this.#engine;
		const setup = this.#setup;
		if (!engine || !setup) return;
		saveLocalSave({
			history: engine.history(),
			names: this.names as string[],
			difficulty: setup.difficulty
		});
	}
}
