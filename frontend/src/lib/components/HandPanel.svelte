<script lang="ts">
	import { EVENT_INFO } from '#lib/game/info.ts';
	import { sortHand } from '#lib/game/actions.ts';
	import { HAND_LIMIT } from '#lib/play/types.ts';
	import type { CityId, MapCity, PlayerView } from '#lib/play/types.ts';
	import CardChip from './CardChip.svelte';

	interface Props {
		view: PlayerView;
		cities: readonly MapCity[];
		onhover?: (city: CityId | null) => void;
		/** In pass-and-play, the seat on screen may also be a non-active player. */
		label?: string;
	}

	let { view, cities, onhover, label = 'Your hand' }: Props = $props();

	const me = $derived(view.viewer !== null ? view.players[view.viewer] : null);
	const hand = $derived(sortHand(me?.hand ?? [], (id) => cities[id].color));
	const over = $derived((me?.hand_size ?? 0) > HAND_LIMIT);
</script>

<section class="panel" aria-label={label}>
	<h2>{label}</h2>
	{#if !me}
		<p class="muted">You are watching this game. Hands are only shown when the room uses open hands.</p>
	{:else}
		<p class="count" class:over>
			{me.hand_size} / {HAND_LIMIT} cards{over ? ': discard required' : ''}
		</p>
		<div class="cards">
			{#each hand as card, i (i)}
				<CardChip
					{card}
					{cities}
					onhover={(on) => onhover?.(on && card.type === 'City' ? card.value : null)}
				/>
			{:else}
				<span class="muted">No cards in hand.</span>
			{/each}
		</div>
		{#if me.stored_event}
			<p class="stored">
				Set aside: <span class="chip">★ {EVENT_INFO[me.stored_event].name}</span>
			</p>
		{/if}
	{/if}
</section>

<style>
	.count {
		margin: 0 0 0.4rem;
		font-size: 0.85rem;
		color: var(--muted);
	}

	.count.over {
		color: var(--bad);
		font-weight: 700;
	}

	.cards {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
	}

	.stored {
		margin: 0.6rem 0 0;
		font-size: 0.9rem;
	}
</style>
