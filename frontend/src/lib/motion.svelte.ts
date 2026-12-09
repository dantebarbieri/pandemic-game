import { untrack } from 'svelte';
import { isMotionPref, MOTION_STORAGE_KEY, resolveReduced, type MotionPref } from './motion-pref';

export type { MotionPref } from './motion-pref';

function loadPref(): MotionPref {
	if (typeof localStorage === 'undefined') return 'auto';
	const raw = localStorage.getItem(MOTION_STORAGE_KEY);
	return isMotionPref(raw) ? raw : 'auto';
}

class MotionStore {
	pref = $state<MotionPref>('auto');
	#system = $state(false);
	#started = false;

	/** True when animation should be replaced by instant or static presentation. */
	get reduced(): boolean {
		return resolveReduced(this.pref, this.#system);
	}

	/** Scale a duration in ms: 0 when motion is reduced. */
	ms(value: number): number {
		return this.reduced ? 0 : value;
	}

	/** Idempotent; call once from the root layout. Keeps `<html data-motion>` in sync. */
	start() {
		if (this.#started || typeof window === 'undefined') return;
		this.#started = true;
		untrack(() => {
			this.pref = loadPref();
		});
		if (window.matchMedia) {
			const mql = window.matchMedia('(prefers-reduced-motion: reduce)');
			this.#system = mql.matches;
			mql.addEventListener('change', (e) => {
				this.#system = e.matches;
			});
		}
		$effect.root(() => {
			$effect(() => {
				document.documentElement.dataset.motion = this.reduced ? 'reduced' : 'full';
			});
		});
	}

	setPref(next: MotionPref) {
		this.pref = next;
		if (typeof localStorage === 'undefined') return;
		if (next === 'auto') localStorage.removeItem(MOTION_STORAGE_KEY);
		else localStorage.setItem(MOTION_STORAGE_KEY, next);
	}
}

/** Single app-wide motion preference. JS-driven animation must check `motion.reduced`. */
export const motion = new MotionStore();
