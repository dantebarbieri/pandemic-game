<script lang="ts">
	import { DISEASES, EVENT_INFO } from '#lib/game/info.ts';
	import type { MapCity, PlayerCard } from '#lib/play/types.ts';
	import DiseaseMark from './DiseaseMark.svelte';

	interface Props {
		card: PlayerCard;
		cities: readonly MapCity[];
		selected?: boolean;
		/** Announce selection state (for cards picked in a dialog). */
		toggle?: boolean;
		disabled?: boolean;
		onclick?: () => void;
		onhover?: (on: boolean) => void;
		compact?: boolean;
	}

	let {
		card,
		cities,
		selected = false,
		toggle = false,
		disabled = false,
		onclick,
		onhover,
		compact = false
	}: Props = $props();

	const city = $derived(card.type === 'City' ? cities[card.value] : null);
	const label = $derived(
		card.type === 'City'
			? `${city?.name ?? 'City'} card, ${city ? DISEASES[city.color].name : ''}`
			: card.type === 'Event'
				? `Event card: ${EVENT_INFO[card.value].name}. ${EVENT_INFO[card.value].short}`
				: 'Epidemic card'
	);
</script>

<svelte:element
	this={onclick ? 'button' : 'span'}
	class="card {card.type.toLowerCase()}"
	class:selected
	class:compact
	type={onclick ? 'button' : undefined}
	aria-pressed={onclick && toggle ? selected : undefined}
	{disabled}
	title={label}
	aria-label={onclick ? label : undefined}
	{onclick}
	onmouseenter={() => onhover?.(true)}
	onmouseleave={() => onhover?.(false)}
	onfocus={() => onhover?.(true)}
	onblur={() => onhover?.(false)}
	role={onclick ? undefined : 'img'}
>
	{#if card.type === 'City' && city}
		<DiseaseMark color={city.color} size={compact ? 15 : 18} />
		<span class="txt">{city.name}</span>
	{:else if card.type === 'Event'}
		<span class="star" aria-hidden="true">★</span>
		<span class="txt">{EVENT_INFO[card.value].name}</span>
	{:else}
		<span class="star" aria-hidden="true">!</span>
		<span class="txt">Epidemic</span>
	{/if}
</svelte:element>

<style>
	.card {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		padding: 0.3rem 0.55rem;
		border-radius: 8px;
		border: 1px solid var(--border);
		background: var(--panel-2);
		font-size: 0.9rem;
		font-weight: 600;
		text-align: left;
		line-height: 1.15;
		min-height: 2.2rem;
	}

	button.card {
		cursor: pointer;
	}

	button.card:hover:not(:disabled) {
		border-color: var(--accent);
	}

	.card.compact {
		padding: 0.15rem 0.4rem;
		font-size: 0.8rem;
		min-height: 1.7rem;
	}

	.card.selected {
		border-color: var(--accent);
		box-shadow: 0 0 0 2px var(--accent);
	}

	.card.event {
		border-style: dashed;
		background: color-mix(in srgb, var(--accent) 14%, var(--panel-2));
	}

	.card.epidemic {
		border-color: var(--bad);
		color: var(--bad);
	}

	.star {
		display: inline-grid;
		place-items: center;
		width: 1.1rem;
		height: 1.1rem;
		font-weight: 800;
	}

	button.card:disabled {
		opacity: 0.55;
		cursor: not-allowed;
	}
</style>
