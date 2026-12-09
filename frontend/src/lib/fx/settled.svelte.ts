import { motion } from '#lib/motion.svelte.ts';
import { fx } from '#lib/fx/player.svelte.ts';

const CAP_MS = 15_000;

/**
 * Turns true once `active()` holds and the effects have been quiet for a moment, and drops back
 * while they play or when `active()` ends. The pause covers the render in which a final state first appears, just
 * before the map hands it to the effects. Reduced motion does not wait, and a cap keeps a stuck
 * effect from hiding the result forever. Call it while a component initialises.
 */
export function settled(active: () => boolean, delay = 180): { readonly ready: boolean } {
	let ready = $state(false);

	$effect(() => {
		if (!active()) {
			ready = false;
			return;
		}
		if (motion.reduced) {
			ready = true;
			return;
		}
		if (fx.busy) {
			ready = false;
			return;
		}
		if (ready) return;
		const timer = setTimeout(() => (ready = true), delay);
		return () => clearTimeout(timer);
	});

	$effect(() => {
		if (!active()) return;
		const timer = setTimeout(() => (ready = true), CAP_MS);
		return () => clearTimeout(timer);
	});

	return {
		get ready() {
			return ready;
		}
	};
}
