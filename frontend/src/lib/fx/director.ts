// Plays timelines one after another. Pure: the caller supplies the clock (`now`, in ms) and
// asks when to wake up next, so it can be tested without timers and driven by setTimeout in the app.

import type { Cue, Timeline } from './types';

interface Sequence {
	cues: readonly Cue[];
	length: number;
	important: boolean;
}

export interface Snapshot {
	/** Cues that have not started, including everything in queued sequences. Chronological. */
	pending: Cue[];
	/** Cues running right now. */
	active: Cue[];
}

export const MAX_QUEUED = 3;

export class Director {
	#queue: Sequence[] = [];
	#start = 0;
	#seen = new WeakSet<object>();
	readonly maxQueued: number;

	constructor(maxQueued = MAX_QUEUED) {
		this.maxQueued = maxQueued;
	}

	get idle(): boolean {
		return this.#queue.length === 0;
	}

	/** Number of sequences running or waiting. */
	get size(): number {
		return this.#queue.length;
	}

	/** Remember a batch as shown without playing anything, e.g. one that was already on screen. */
	markSeen(key: object): void {
		this.#seen.add(key);
	}

	hasSeen(key: object): boolean {
		return this.#seen.has(key);
	}

	/**
	 * Queue the timeline of a batch. A batch is accepted once: a key seen before, or a timeline with
	 * nothing to show, is ignored. When too many sequences pile up the oldest waiting ones are dropped
	 * (the running one and any that carry a win or loss are kept).
	 */
	enqueue(key: object, timeline: Timeline, now: number): boolean {
		if (this.#seen.has(key)) return false;
		this.#seen.add(key);
		if (timeline.cues.length === 0) return false;
		this.advance(now);
		if (this.#queue.length === 0) this.#start = now;
		this.#queue.push({ cues: timeline.cues, length: Math.max(1, timeline.length), important: timeline.important });
		while (this.#queue.length > this.maxQueued) {
			const drop = this.#queue.findIndex((s, i) => i > 0 && !s.important);
			if (drop < 0) break;
			this.#queue.splice(drop, 1);
		}
		return true;
	}

	/** Move on to the sequences that are due at `now`. Returns true when the queue changed. */
	advance(now: number): boolean {
		let changed = false;
		while (this.#queue.length > 0 && now - this.#start >= this.#queue[0].length) {
			this.#queue.shift();
			this.#start = now;
			changed = true;
		}
		return changed;
	}

	snapshot(now: number): Snapshot {
		const out: Snapshot = { pending: [], active: [] };
		this.#queue.forEach((seq, i) => {
			const elapsed = i === 0 ? now - this.#start : -1;
			for (const cue of seq.cues) {
				if (elapsed < cue.at) out.pending.push(cue);
				else if (elapsed < cue.at + cue.dur) out.active.push(cue);
			}
		});
		return out;
	}

	/** Milliseconds until the snapshot next changes, or null when nothing is playing. */
	nextWake(now: number): number | null {
		const head = this.#queue[0];
		if (!head) return null;
		const elapsed = now - this.#start;
		let next = head.length;
		for (const cue of head.cues) {
			if (cue.at > elapsed) next = Math.min(next, cue.at);
			const end = cue.at + cue.dur;
			if (end > elapsed) next = Math.min(next, end);
		}
		return Math.max(0, next - elapsed);
	}

	/** Finish everything at once. */
	skip(): void {
		this.#queue = [];
	}

	/** Forget everything, including which batches were seen (a new game starts). */
	reset(): void {
		this.#queue = [];
		this.#seen = new WeakSet();
	}
}
