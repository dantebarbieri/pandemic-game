import { appendBatch, type LogBatch } from '#lib/game/log.ts';
import { nextBatchId } from '#lib/lab/sim.ts';
import { sceneBatch, type GameScene } from '#lib/lab/scenes.ts';
import { toasts } from '#lib/play/toasts.svelte.ts';
import type { GameSource } from '#lib/play/controller.ts';
import { awaitedSeat } from '#lib/play/seating.ts';
import type { GameEvent, PlayerAction, PlayerView } from '#lib/play/types.ts';

/** Delay between mounting an autoplayed scene and its events arriving. */
export const AUTOPLAY_DELAY_MS = 500;
/** Pause between resetting a scene and replaying it, so effects see the reset first. */
export const REPLAY_GAP_MS = 150;

/** `idle` before a scene is loaded, `before` while waiting for its events, `final` once shown. */
export type ScenePhase = 'idle' | 'before' | 'final';

/**
 * Feeds the real game screen from a prepared scene instead of a rules engine. Scenes backed by a
 * live engine apply submitted actions for real; the others only record them.
 */
export class ScriptedController implements GameSource {
	view = $state.raw<PlayerView | null>(null);
	names = $state.raw<string[]>([]);
	batches = $state.raw<LogBatch[]>([]);
	lastEvents = $state.raw<GameEvent[]>([]);
	phase = $state<ScenePhase>('idle');
	/** How many times the scene's events have been delivered since it loaded. */
	plays = $state(0);
	submitted = $state.raw<PlayerAction[]>([]);

	#scene: GameScene | null = null;
	#timer: ReturnType<typeof setTimeout> | null = null;

	get hasEvents(): boolean {
		return (this.#scene?.events.length ?? 0) > 0;
	}

	get live(): boolean {
		return this.#scene?.engine != null;
	}

	/** Show a scene. With `autoplay` (and events to play) it starts from the "before" state. */
	load(scene: GameScene, autoplay: boolean) {
		this.#clear();
		this.#scene = scene;
		this.names = scene.names;
		this.submitted = [];
		this.plays = 0;
		this.lastEvents = [];
		if (autoplay && this.hasEvents) {
			this.#showBefore();
			this.#timer = setTimeout(() => this.play(), AUTOPLAY_DELAY_MS);
		} else {
			this.#showFinal();
		}
	}

	/** Deliver the scene's events now: the view moves to its final state and the batch is logged. */
	play() {
		const scene = this.#scene;
		if (!scene || !this.hasEvents) return;
		this.#clear();
		this.view = scene.after;
		this.lastEvents = [...scene.events];
		this.batches = appendBatch(scene.history, sceneBatch(scene));
		this.plays += 1;
		this.phase = 'final';
	}

	/** Reset to the "before" state, then deliver the events again after a short gap. */
	replay() {
		if (!this.#scene || !this.hasEvents) return;
		this.#clear();
		this.#showBefore();
		this.#timer = setTimeout(() => this.play(), REPLAY_GAP_MS);
	}

	/** Back to the first frame without playing, for scenes that should be inspected by hand. */
	reset() {
		if (!this.#scene) return;
		this.#clear();
		if (this.hasEvents) this.#showBefore();
		else this.#showFinal();
	}

	submit(action: PlayerAction) {
		const scene = this.#scene;
		if (!scene) return;
		this.submitted = [...this.submitted, action];
		const engine = scene.engine;
		const scripted = scene.script?.[action.type];
		if (!engine && scripted) {
			this.lastEvents = scripted.events;
			this.batches = appendBatch(this.batches, {
				id: nextBatchId(this.batches),
				actor: scene.seat,
				events: scripted.events
			});
			this.view = scripted.view;
			return;
		}
		if (!engine || this.view === null) {
			toasts.info('Lab scene: this state is scripted, so actions are not applied.');
			return;
		}
		const seat = this.view.viewer;
		if (seat === null) return;
		const reply = engine.apply(seat, action, null);
		if (!reply.ok) {
			toasts.error(reply.error.message);
			return;
		}
		this.lastEvents = reply.events;
		this.batches = appendBatch(this.batches, {
			id: nextBatchId(this.batches),
			actor: seat,
			events: reply.events
		});
		const next = awaitedSeat(engine.view(null).waiting);
		this.view = engine.view(next ?? seat);
	}

	dispose() {
		this.#clear();
		this.#scene?.engine?.dispose();
		this.#scene = null;
	}

	#clear() {
		if (this.#timer !== null) clearTimeout(this.#timer);
		this.#timer = null;
	}

	#showBefore() {
		const scene = this.#scene!;
		this.view = scene.before;
		this.batches = scene.history;
		this.lastEvents = [];
		this.phase = 'before';
	}

	#showFinal() {
		const scene = this.#scene!;
		this.view = scene.after;
		this.batches = this.hasEvents ? appendBatch(scene.history, sceneBatch(scene)) : scene.history;
		this.lastEvents = [];
		this.phase = 'final';
	}
}
