<script lang="ts">
	import { untrack } from 'svelte';
	import type { CityId, MapCity } from '#lib/play/types.ts';
	import DiseaseMark from './DiseaseMark.svelte';
	import Modal from './Modal.svelte';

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

<Modal title="Forecast: set the order" dismissible={false}>
	<p>
		The first card is drawn next. Use the arrows to rearrange, then confirm. Everyone else is waiting for you.
	</p>
	<ol>
		{#each order as id, i (id)}
			<li>
				<span class="pos" aria-hidden="true">{i + 1}</span>
				<DiseaseMark color={cities[id].color} size={18} />
				<span class="name">{cities[id].name}</span>
				<span class="move">
					<button
						type="button"
						class="btn small"
						disabled={i === 0}
						aria-label="Move {cities[id].name} up"
						onclick={() => move(i, -1)}>▲</button
					>
					<button
						type="button"
						class="btn small"
						disabled={i === order.length - 1}
						aria-label="Move {cities[id].name} down"
						onclick={() => move(i, 1)}>▼</button
					>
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
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.4rem;
	}

	li {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding: 0.35rem 0.6rem;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--panel-2);
	}

	.pos {
		width: 1.4rem;
		text-align: center;
		font-weight: 700;
		color: var(--muted);
	}

	.name {
		flex: 1;
		font-weight: 600;
	}

	.move {
		display: inline-flex;
		gap: 0.3rem;
	}
</style>
