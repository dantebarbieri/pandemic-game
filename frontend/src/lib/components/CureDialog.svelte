<script lang="ts">
	import { untrack } from 'svelte';
	import { cureCandidates, cureColors, cureSize, matchCure } from '#lib/game/actions.ts';
	import { diseaseName } from '#lib/game/info.ts';
	import type { ActionOf, CityId, Color, MapCity } from '#lib/play/types.ts';
	import CardChip from './CardChip.svelte';
	import DiseaseMark from './DiseaseMark.svelte';
	import Modal from './Modal.svelte';
	import Vial from './ui/Vial.svelte';

	interface Props {
		cures: readonly ActionOf<'DiscoverCure'>[];
		cities: readonly MapCity[];
		onsubmit: (action: ActionOf<'DiscoverCure'>) => void;
		onclose: () => void;
	}

	let { cures, cities, onsubmit, onclose }: Props = $props();

	const colors = $derived(cureColors(cures));
	let color = $state<Color>(untrack(() => cureColors(cures)[0] ?? 'Blue'));
	let selected = $state<CityId[]>([]);

	const candidates = $derived(cureCandidates(cures, color));
	const size = $derived(cureSize(cures, color));
	const match = $derived(matchCure(cures, color, selected));

	// With exactly as many candidates as needed there is nothing to choose.
	$effect(() => {
		selected = candidates.length === size ? [...candidates] : [];
	});

	function toggle(id: CityId) {
		if (selected.includes(id)) selected = selected.filter((s) => s !== id);
		else if (selected.length < size) selected = [...selected, id];
	}
</script>

<Modal title="Discover a cure" {onclose}>
	{#snippet lead()}
		<Vial {color} status="Cured" size={44} />
	{/snippet}
	{#if colors.length > 1}
		<div class="colors" role="group" aria-label="Disease">
			{#each colors as c (c)}
				<button type="button" class="btn small" aria-pressed={c === color} onclick={() => (color = c)}>
					<DiseaseMark color={c} size={16} />
					{diseaseName(c)}
				</button>
			{/each}
		</div>
	{/if}
	<p class="ask">
		Choose {size} {diseaseName(color).toLowerCase()} cards to discard.
		<span class="meter" aria-hidden="true">
			{#each Array.from({ length: size }, (_, i) => i) as i (i)}
				<i class:on={i < selected.length}></i>
			{/each}
		</span>
		<span class="muted">({selected.length} chosen)</span>
	</p>
	<div class="cards">
		{#each candidates as id (id)}
			<CardChip
				card={{ type: 'City', value: id }}
				{cities}
				toggle
				selected={selected.includes(id)}
				onclick={() => toggle(id)}
			/>
		{/each}
	</div>
	{#snippet actions()}
		<button type="button" class="btn ghost" onclick={onclose}>Cancel</button>
		<button type="button" class="btn primary" disabled={!match} onclick={() => match && onsubmit(match)}>
			Discover cure
		</button>
	{/snippet}
</Modal>

<style>
	.colors {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		margin-bottom: 0.8rem;
	}

	.ask {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.2rem 0.6rem;
		margin: 0 0 0.9rem;
	}

	.meter {
		display: inline-flex;
		gap: 0.2rem;
	}

	.meter i {
		width: 0.8rem;
		height: 0.8rem;
		border-radius: 50%;
		border: 2px solid var(--accent);
	}

	.meter i.on {
		background: var(--accent);
	}

	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(5.2rem, 1fr));
		gap: 0.8rem 0.6rem;
		padding: 0.4rem 0.3rem 0.3rem;
	}
</style>
