<script lang="ts">
	import type { Color } from '#lib/play/types.ts';
	import { DISEASES } from '#lib/game/info.ts';
	import Icon from './Icon.svelte';

	interface Props {
		label: string;
		count: number;
		tone: 'player' | 'infection' | 'removed';
		/** Colour of the newest card, shown on the top card of the stack. */
		topColor?: Color | null;
		/** True when the newest card is an event card. */
		topEvent?: boolean;
		onclick: () => void;
	}

	let { label, count, tone, topColor = null, topEvent = false, onclick }: Props = $props();

	const top = $derived(topColor ? DISEASES[topColor] : null);
	const layers = $derived(Math.min(3, Math.max(count > 0 ? 1 : 0, Math.ceil(count / 3))));
</script>

<button
	type="button"
	class="pile {tone}"
	class:empty={count === 0}
	style={top ? `--hi:${top.hi};--lo:${top.lo}` : undefined}
	{onclick}
	aria-label="{label}: {count} {count === 1 ? 'card' : 'cards'}. Open the list."
>
	<span class="stack" aria-hidden="true">
		{#each Array.from({ length: layers }, (_, i) => i) as i (i)}
			<span class="layer l{layers - 1 - i}"></span>
		{/each}
		<span class="top" class:event={topEvent} class:colored={!!top}>
			{#if tone === 'removed'}<Icon name="x" size={14} />
			{:else if tone === 'infection'}<Icon name="virus" size={14} />
			{:else if topEvent}<Icon name="event" size={14} />
			{:else}<Icon name="cards" size={14} />{/if}
		</span>
	</span>
	<span class="lbl">{label}</span>
	<span class="n">{count}</span>
</button>

<style>
	.pile {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 0.15rem;
		padding: 0.55rem 0.3rem 0.45rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border);
		background: color-mix(in srgb, var(--bg-elev) 80%, transparent);
		color: var(--fg);
		font: inherit;
		cursor: pointer;
		transition:
			transform 0.15s var(--ease),
			border-color 0.15s var(--ease),
			background 0.15s var(--ease);
	}

	.pile:hover {
		transform: translateY(-2px);
		border-color: var(--accent);
		background: var(--panel-2);
	}

	.pile:active {
		transform: translateY(0);
	}

	.stack {
		position: relative;
		width: 2.2rem;
		height: 2.9rem;
		margin-bottom: 0.15rem;
	}

	.layer,
	.top {
		position: absolute;
		inset: 0;
		border-radius: 0.34rem;
		border: 1px solid var(--card-line);
		background: linear-gradient(180deg, var(--card-face), var(--card-face-2));
		box-shadow: 0 1px 2px rgba(0, 0, 0, 0.45);
	}

	.layer.l0 {
		translate: 0 0;
	}

	.layer.l1 {
		translate: 3px -3px;
		rotate: 4deg;
	}

	.layer.l2 {
		translate: -3px -5px;
		rotate: -5deg;
	}

	.top {
		display: grid;
		place-items: center;
		color: var(--card-ink);
		background:
			linear-gradient(180deg, rgba(255, 255, 255, 0.35), transparent 50%),
			linear-gradient(180deg, var(--card-face), var(--card-face-2));
	}

	.top.colored {
		background:
			linear-gradient(180deg, rgba(255, 255, 255, 0.25), transparent 45%),
			linear-gradient(180deg, var(--hi), var(--lo));
		color: #fff;
		border-color: color-mix(in srgb, var(--lo) 70%, #000);
	}

	.top.event {
		background: linear-gradient(180deg, #4b6fd6, #14224f);
		color: #ffe9a8;
		border-color: #14224f;
	}

	.infection .top {
		background: linear-gradient(180deg, #3b2b2b, #1d1517);
		color: #ffb4a8;
		border-color: #5a2b2b;
	}

	.infection .top.colored {
		background:
			linear-gradient(180deg, rgba(255, 255, 255, 0.2), transparent 45%),
			linear-gradient(180deg, var(--hi), var(--lo));
		color: #fff;
	}

	.removed .top {
		background: repeating-linear-gradient(-45deg, #2b3445 0 4px, #222a38 4px 8px);
		color: var(--muted);
		border-color: var(--border-strong);
	}

	.empty .stack {
		opacity: 0.4;
	}

	.lbl {
		font-size: 0.72rem;
		font-weight: 700;
		color: var(--muted);
		text-align: center;
		line-height: 1.15;
	}

	.n {
		font-family: var(--font-display);
		font-size: 1.15rem;
		font-weight: 700;
		line-height: 1;
		color: var(--fg-strong);
	}
</style>
