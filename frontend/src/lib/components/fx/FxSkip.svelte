<script lang="ts">
	import { fx } from '#lib/fx/player.svelte.ts';
	import type { CueKind } from '#lib/fx/types.ts';
	import { motion } from '#lib/motion.svelte.ts';

	const HEAVY: ReadonlySet<CueKind> = new Set(['card', 'ripple', 'travel', 'banner', 'burst', 'shimmer', 'wash']);

	const heavy = $derived(!motion.reduced && [...fx.active, ...fx.pending].some((c) => HEAVY.has(c.kind)));

	// The button waits a moment so quick moves never flash it.
	let shown = $state(false);
	$effect(() => {
		if (!heavy) {
			shown = false;
			return;
		}
		const timer = setTimeout(() => (shown = true), 650);
		return () => clearTimeout(timer);
	});
</script>

<!-- The slot always takes its space, so showing or hiding the button never moves anything. -->
<span class="slot">
	<button type="button" class="skip" class:shown onclick={() => fx.skip()}>Skip animation <kbd>Esc</kbd></button>
</span>

<style>
	.slot {
		display: inline-flex;
		flex: none;
		align-items: center;
		justify-content: flex-end;
		width: 11rem;
		height: 2rem;
		margin-left: auto;
	}

	.skip {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 0.5rem;
		width: 100%;
		height: 100%;
		padding: 0 0.8rem;
		border-radius: 999px;
		font: inherit;
		font-size: 0.82rem;
		font-weight: 600;
		color: var(--fg);
		background: color-mix(in srgb, var(--panel, #141c28) 92%, #000);
		border: 1px solid var(--border);
		cursor: pointer;
		visibility: hidden;
		opacity: 0;
		transition:
			opacity 240ms ease-out,
			visibility 0s 240ms;
	}

	.skip.shown {
		visibility: visible;
		opacity: 1;
		transition: opacity 240ms ease-out;
	}

	.skip:hover {
		border-color: var(--accent);
	}

	.skip:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	kbd {
		font: inherit;
		font-size: 0.7rem;
		padding: 0 0.35rem;
		border-radius: 4px;
		border: 1px solid var(--border);
		color: var(--muted);
	}

	@media (max-width: 520px) {
		.slot {
			width: 8.5rem;
		}

		kbd {
			display: none;
		}
	}
</style>
