<script lang="ts">
	import { DISEASES, EVENT_INFO } from '#lib/game/info.ts';
	import type { MapCity, PlayerCard } from '#lib/play/types.ts';
	import CardFace from './cards/CardFace.svelte';
	import DiseaseMark from './DiseaseMark.svelte';
	import Icon from './ui/Icon.svelte';

	interface Props {
		card: PlayerCard;
		cities: readonly MapCity[];
		selected?: boolean;
		/** Announce selection state (for cards picked in a dialog). */
		toggle?: boolean;
		disabled?: boolean;
		onclick?: () => void;
		onhover?: (on: boolean) => void;
		/** `chip` is an inline pill; `tile` fills its grid cell; `mini` and `feature` have fixed widths. */
		size?: 'tile' | 'chip' | 'mini' | 'feature';
		/** Same as `size="chip"`, kept for older call sites. */
		compact?: boolean;
		/** Resting rotation in degrees (hands fan out slightly). */
		tilt?: number;
	}

	let {
		card,
		cities,
		selected = false,
		toggle = false,
		disabled = false,
		onclick,
		onhover,
		size = 'tile',
		compact = false,
		tilt = 0
	}: Props = $props();

	const shape = $derived(compact ? 'chip' : size);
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
	class="card {card.type.toLowerCase()} {shape}"
	class:selected
	class:interactive={!!onclick}
	style={tilt ? `--tilt:${tilt}deg` : undefined}
	type={onclick ? 'button' : undefined}
	aria-pressed={onclick && toggle ? selected : undefined}
	{disabled}
	title={label}
	aria-label={label}
	{onclick}
	onmouseenter={() => onhover?.(true)}
	onmouseleave={() => onhover?.(false)}
	onfocus={() => onhover?.(true)}
	onblur={() => onhover?.(false)}
	role={onclick ? undefined : 'img'}
>
	{#if shape === 'chip'}
		{#if card.type === 'City' && city}
			<DiseaseMark color={city.color} size={16} />
			<span class="txt">{city.name}</span>
		{:else if card.type === 'Event'}
			<span class="glyph event"><Icon name="event" size={14} /></span>
			<span class="txt">{EVENT_INFO[card.value].name}</span>
		{:else}
			<span class="glyph epi"><Icon name="virus" size={14} /></span>
			<span class="txt">Epidemic</span>
		{/if}
	{:else}
		<CardFace {card} {cities} />
		{#if toggle && selected}
			<span class="tick" aria-hidden="true"><Icon name="check" size={12} stroke={3.4} /></span>
		{/if}
	{/if}
</svelte:element>

<style>
	.card {
		position: relative;
		display: block;
		padding: 0;
		margin: 0;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		transform: rotate(var(--tilt, 0deg));
		transition:
			transform 0.18s var(--ease),
			filter 0.18s,
			opacity 0.18s;
	}

	.card.tile {
		width: 100%;
	}

	.card.mini {
		width: 3.7rem;
	}

	.card.feature {
		width: 11.5rem;
	}

	.card.tile,
	.card.mini,
	.card.feature {
		filter: drop-shadow(0 2px 2px rgba(0, 0, 0, 0.35)) drop-shadow(0 8px 10px rgba(0, 0, 0, 0.18));
	}

	.card.interactive {
		cursor: pointer;
	}

	.card.interactive:hover:not(:disabled),
	.card.interactive:focus-visible {
		transform: translateY(-5px) rotate(calc(var(--tilt, 0deg) * 0.35)) scale(1.03);
		filter: drop-shadow(0 4px 3px rgba(0, 0, 0, 0.35)) drop-shadow(0 14px 16px rgba(0, 0, 0, 0.3));
		z-index: 2;
	}

	.card.interactive:active:not(:disabled) {
		transform: translateY(-2px) scale(1);
	}

	.card:focus-visible {
		outline: 3px solid var(--focus);
		outline-offset: 3px;
		border-radius: 10px;
	}

	.card.selected {
		transform: translateY(-6px) rotate(0deg);
		z-index: 2;
		filter: drop-shadow(0 0 2px var(--accent))
			drop-shadow(0 0 9px color-mix(in srgb, var(--accent) 70%, transparent))
			drop-shadow(0 10px 12px rgba(0, 0, 0, 0.35));
	}

	.card:disabled {
		opacity: 0.5;
		cursor: not-allowed;
		filter: grayscale(0.55) drop-shadow(0 2px 2px rgba(0, 0, 0, 0.3));
	}

	.tick {
		position: absolute;
		right: -5px;
		top: -5px;
		width: 1.35rem;
		height: 1.35rem;
		display: grid;
		place-items: center;
		border-radius: 50%;
		background: var(--accent);
		color: var(--accent-ink);
		box-shadow: 0 1px 3px rgba(0, 0, 0, 0.5);
		z-index: 3;
	}

	/* chip: an inline pill for lists and dense places */
	.card.chip {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		min-height: 1.9rem;
		padding: 0.2rem 0.6rem 0.2rem 0.45rem;
		border-radius: 999px;
		border: 1px solid var(--border);
		background: linear-gradient(180deg, color-mix(in srgb, white 5%, var(--panel-2)), var(--panel-2));
		font-size: 0.86rem;
		font-weight: 650;
		line-height: 1.15;
		transform: none;
		box-shadow: inset 0 1px 0 var(--hairline-hi);
	}

	.card.chip.interactive:hover:not(:disabled) {
		transform: translateY(-1px);
		border-color: var(--accent);
		filter: none;
	}

	.card.chip.selected {
		transform: none;
		border-color: var(--accent);
		box-shadow:
			0 0 0 2px var(--accent),
			0 0 14px -2px color-mix(in srgb, var(--accent) 55%, transparent);
		filter: none;
	}

	.card.chip.event {
		border-style: dashed;
		background: color-mix(in srgb, var(--accent) 14%, var(--panel-2));
	}

	.card.chip.epidemic {
		border-color: var(--bad);
		color: var(--bad);
	}

	.glyph {
		display: inline-grid;
		place-items: center;
		width: 1.1rem;
		height: 1.1rem;
	}

	.glyph.event {
		color: var(--accent-text);
	}
</style>
