import { motion } from '#lib/motion.svelte.ts';
import type { GameEvent } from '#lib/play/types.ts';
import { Director } from './director';
import { buildTimeline, type TimelineContext } from './timeline';
import type { Cue } from './types';

const now = () => (typeof performance !== 'undefined' ? performance.now() : Date.now());

/**
 * Plays the effects of the batches a game screen is given. One shared instance: the map, its
 * overlay and the end screen all read it. It never holds back game state, only its presentation.
 */
class FxPlayer {
	/** Cues that have not started yet (they are about changes the view already shows). */
	pending = $state.raw<readonly Cue[]>([]);
	/** Cues running right now. */
	active = $state.raw<readonly Cue[]>([]);
	/** Counts snap-backs (undo/reset), so the board can show a brief cue. */
	rewind = $state(0);

	#director = new Director();
	#timer: ReturnType<typeof setTimeout> | null = null;
	#attached = false;

	get busy(): boolean {
		return this.pending.length > 0 || this.active.length > 0;
	}

	/**
	 * Called when a game map mounts. Returns true when one was mounted before in this page: only
	 * then can unseen batches be real news (a hand-over between local players) rather than history
	 * restored by a reload or a deep link.
	 */
	attach(): boolean {
		const before = this.#attached;
		this.#attached = true;
		return before;
	}

	markSeen(events: readonly GameEvent[]): void {
		this.#director.markSeen(events);
	}

	/** Play a batch of events once; later offers of the same array are ignored. */
	offer(events: readonly GameEvent[], ctx: TimelineContext): void {
		if (events.length === 0 || this.#director.hasSeen(events)) return;
		// An undo or reset restores an earlier state: snap to it, never replay anything forward.
		if (events.some((e) => e.type === 'PlanUndone' || e.type === 'PlanReset')) {
			this.#director.skip();
			this.#director.markSeen(events);
			this.#sync();
			this.rewind += 1;
			return;
		}
		const quiet = events.some((e) => e.type === 'GameStarted') || (typeof document !== 'undefined' && document.hidden);
		if (quiet) {
			this.#director.markSeen(events);
			return;
		}
		const timeline = buildTimeline(events, ctx, { reduced: motion.reduced });
		if (this.#director.enqueue(events, timeline, now())) this.#sync();
	}

	/** Complete everything instantly; the board is already in its final state. */
	skip(): void {
		this.#director.skip();
		this.#sync();
	}

	reset(): void {
		this.#director.reset();
		this.#sync();
	}

	#sync = () => {
		if (this.#timer !== null) clearTimeout(this.#timer);
		this.#timer = null;
		const t = now();
		this.#director.advance(t);
		const snap = this.#director.snapshot(t);
		this.pending = snap.pending;
		this.active = snap.active;
		const wake = this.#director.nextWake(t);
		if (wake !== null) this.#timer = setTimeout(this.#sync, wake + 8);
	};
}

export const fx = new FxPlayer();
