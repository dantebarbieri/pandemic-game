<script lang="ts">
	import type { Snippet } from 'svelte';
	import { COLORS } from '#lib/play/types.ts';
	import { diseaseName, lossText } from '#lib/game/info.ts';
	import type { Outcome, PlayerView } from '#lib/play/types.ts';

	interface Props {
		outcome: Outcome;
		view: PlayerView;
		children?: Snippet;
	}

	let { outcome, view, children }: Props = $props();

	const won = $derived(outcome === 'Won');
	const cured = $derived(COLORS.filter((_, i) => view.cures[i] !== 'Uncured'));
</script>

<section class="over panel" class:won aria-label="Game result" aria-live="polite">
	<h2>{won ? 'Victory' : 'Defeat'}</h2>
	<p class="headline">
		{#if outcome === 'Won'}
			All four diseases are cured. The world is safe.
		{:else}
			{lossText(outcome.Lost.reason)}
		{/if}
	</p>
	<ul class="stats">
		<li>Turns: {view.turn_number}</li>
		<li>Outbreaks: {view.outbreaks} of 8</li>
		<li>Epidemics drawn: {view.epidemics_drawn} of {view.epidemics_total}</li>
		<li>
			Cures: {cured.length === 0 ? 'none' : cured.map((c) => diseaseName(c)).join(', ')}
		</li>
		<li>Difficulty: {view.difficulty}</li>
	</ul>
	{#if children}
		<div class="actions">{@render children()}</div>
	{/if}
</section>

<style>
	.over {
		border-color: var(--bad);
	}

	.over.won {
		border-color: var(--good);
	}

	h2 {
		font-size: 1.6rem !important;
		text-transform: none !important;
		letter-spacing: 0 !important;
		color: var(--bad) !important;
		margin-bottom: 0.3rem !important;
	}

	.won h2 {
		color: var(--good) !important;
	}

	.headline {
		font-size: 1.05rem;
		font-weight: 600;
	}

	.stats {
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem 1.2rem;
		list-style: none;
		margin: 0 0 0.9rem;
		padding: 0;
		color: var(--muted);
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}
</style>
