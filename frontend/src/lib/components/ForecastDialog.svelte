<script lang="ts">
	import { untrack } from 'svelte';
	import { diseaseName } from '#lib/game/info.ts';
	import type { CityId, MapCity } from '#lib/play/types.ts';
	import DiseaseMark from './DiseaseMark.svelte';
	import Modal from './Modal.svelte';
	import Icon from './ui/Icon.svelte';

	interface Props {
		/** Revealed infection cards, top first. */
		cards: readonly CityId[];
		cities: readonly MapCity[];
		onsubmit: (order: CityId[]) => void;
	}

	let { cards, cities, onsubmit }: Props = $props();

	let order = $state<CityId[]>(untrack(() => [...cards]));
	let live = $state('');

	function move(index: number, delta: -1 | 1) {
		const target = index + delta;
		if (target < 0 || target >= order.length) return;
		const next = [...order];
		[next[index], next[target]] = [next[target], next[index]];
		order = next;
		live = `${cities[next[target]].name} is now position ${target + 1} of ${next.length}.`;
	}

	function reset() {
		order = [...cards];
		live = 'Order reset.';
	}
</script>

<Modal title="Forecast: set the order" dismissible={false} size="sm">
	{#snippet lead()}
		<span class="lead-ic"><Icon name="eye" size={20} /></span>
	{/snippet}
	<p class="intro">
		The first card is drawn next. Use the arrows to rearrange, then confirm. Everyone else is waiting for you.
	</p>
	<ol>
		{#each order as id, i (id)}
			{@const color = cities[id].color}
			<li style:--c="var(--disease-{color.toLowerCase()})">
				<span class="pos" aria-hidden="true">{i + 1}</span>
				<DiseaseMark {color} size={18} />
				<span class="name">
					{cities[id].name}
					<span class="dz">{diseaseName(color)}</span>
				</span>
				{#if i === 0}<span class="chip next">Drawn first</span>{/if}
				<span class="move">
					<button
						type="button"
						class="btn small icon"
						disabled={i === 0}
						aria-label="Move {cities[id].name} up"
						onclick={() => move(i, -1)}
					>
						<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M6 15l6-6 6 6" /></svg>
					</button>
					<button
						type="button"
						class="btn small icon"
						disabled={i === order.length - 1}
						aria-label="Move {cities[id].name} down"
						onclick={() => move(i, 1)}
					>
						<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
					</button>
				</span>
			</li>
		{/each}
	</ol>
	<p class="sr-only" aria-live="polite">{live}</p>
	{#snippet actions()}
		<button type="button" class="btn ghost" onclick={reset}>Reset</button>
		<button type="button" class="btn primary" onclick={() => onsubmit(order)}>Confirm order</button>
	{/snippet}
</Modal>

<style>
	.lead-ic {
		display: inline-grid;
		place-items: center;
		width: 2.3rem;
		height: 2.3rem;
		border-radius: 50%;
		background: color-mix(in srgb, var(--accent) 22%, var(--bg-elev));
		color: var(--accent-text);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 35%, transparent);
	}

	.intro {
		margin: 0 0 0.8rem;
	}

	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.45rem;
	}

	li {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding: 0.4rem 0.5rem 0.4rem 0.7rem;
		border: 1px solid var(--border);
		border-left: 4px solid var(--c, var(--border));
		border-radius: var(--radius-sm);
		background: linear-gradient(180deg, color-mix(in srgb, white 4%, var(--panel-2)), var(--panel-2));
	}

	.pos {
		width: 1.4rem;
		text-align: center;
		font-family: var(--font-display);
		font-size: 1.2rem;
		font-weight: 700;
		color: var(--accent-text);
	}

	.name {
		flex: 1;
		display: grid;
		font-weight: 650;
		line-height: 1.2;
	}

	.dz {
		font-size: 0.78rem;
		font-weight: 500;
		color: var(--muted);
	}

	.next {
		font-size: 0.72rem;
	}

	.move {
		display: inline-flex;
		gap: 0.3rem;
	}

	.icon {
		width: 2.1rem;
		padding: 0;
		justify-content: center;
	}

	.icon svg {
		fill: none;
		stroke: currentColor;
		stroke-width: 2.4;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
</style>
