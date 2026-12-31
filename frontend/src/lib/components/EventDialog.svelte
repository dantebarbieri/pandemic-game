<script lang="ts">
	import { untrack } from 'svelte';
	import { EVENT_INFO } from '#lib/game/info.ts';
	import type { SeatBot } from '#lib/play/bot-info.svelte.ts';
	import { seatLabel } from '#lib/play/seating.ts';
	import { MAX_STATIONS } from '#lib/play/types.ts';
	import type { CityId, EventOffer, EventPlay, MapCity, PlayerView } from '#lib/play/types.ts';
	import CardChip from './CardChip.svelte';
	import Modal from './Modal.svelte';

	interface Props {
		offer: EventOffer;
		view: PlayerView;
		cities: readonly MapCity[];
		names: readonly string[];
		/** The bot in each seat, `null` for a human. */
		bots?: readonly (SeatBot | null)[];
		onsubmit: (play: EventPlay) => void;
		onclose: () => void;
	}

	let { offer, view, cities, names, bots = [], onsubmit, onclose }: Props = $props();

	const info = $derived(EVENT_INFO[offer.event]);
	const byName = $derived(
		cities.map((c) => c.id).sort((a, b) => cities[a].name.localeCompare(cities[b].name))
	);

	let pawn = $state(untrack(() => view.viewer ?? 0));
	let dest = $state<CityId | null>(null);
	let removeFrom = $state<CityId | null>(null);
	let discardPick = $state<CityId | null>(null);

	const stationCities = $derived(byName.filter((id) => view.cities[id].station));
	const needsRemoval = $derived(stationCities.length >= MAX_STATIONS);
	const grantTargets = $derived(byName.filter((id) => !view.cities[id].station));
	const airliftTargets = $derived(byName.filter((id) => id !== view.players[pawn]?.location));

	const play = $derived.by((): EventPlay | null => {
		switch (offer.event) {
			case 'Airlift':
				return dest === null ? null : { type: 'Airlift', target: pawn, to: dest };
			case 'Forecast':
				return { type: 'Forecast' };
			case 'GovernmentGrant':
				if (dest === null || (needsRemoval && removeFrom === null)) return null;
				return { type: 'GovernmentGrant', to: dest, remove_from: needsRemoval ? removeFrom : null };
			case 'OneQuietNight':
				return { type: 'OneQuietNight' };
			case 'ResilientPopulation':
				return discardPick === null ? null : { type: 'ResilientPopulation', city: discardPick };
		}
	});

	const confirmLabel = $derived(`Play ${info.name}`);
</script>

<Modal title={info.name} {onclose}>
	<div class="hero">
		<div class="art"><CardChip card={{ type: 'Event', value: offer.event }} {cities} /></div>
		<p class="muted">{info.short}</p>
	</div>

	{#if offer.event === 'Airlift'}
		<label class="field">
			Pawn to move
			<select
				bind:value={pawn}
				onchange={() => {
					if (dest !== null && dest === view.players[pawn]?.location) dest = null;
				}}
			>
				{#each view.players as _p, seat (seat)}
					<option value={seat}>
						{seatLabel(names, seat, view)}{bots[seat] ? ' · Bot' : ''}, in {cities[view.players[seat].location].name}
					</option>
				{/each}
			</select>
		</label>
		{#if pawn !== view.viewer}
			<p class="note">That player has to approve the airlift.</p>
		{/if}
		<label class="field">
			Destination
			<select bind:value={dest}>
				<option value={null} disabled>Choose a city</option>
				{#each airliftTargets as id (id)}
					<option value={id}>{cities[id].name}</option>
				{/each}
			</select>
		</label>
	{:else if offer.event === 'GovernmentGrant'}
		<label class="field">
			Build in
			<select bind:value={dest}>
				<option value={null} disabled>Choose a city</option>
				{#each grantTargets as id (id)}
					<option value={id}>{cities[id].name}</option>
				{/each}
			</select>
		</label>
		{#if needsRemoval}
			<label class="field">
				All {MAX_STATIONS} stations are built. Take the station from
				<select bind:value={removeFrom}>
					<option value={null} disabled>Choose a station</option>
					{#each stationCities as id (id)}
						<option value={id}>{cities[id].name}</option>
					{/each}
				</select>
			</label>
		{:else}
			<p class="muted">A new station is built; nothing has to be removed.</p>
		{/if}
	{:else if offer.event === 'ResilientPopulation'}
		<p>Choose the infection card to remove from the game:</p>
		<div class="cards">
			{#each [...view.infection_discard].sort((a, b) => cities[a].name.localeCompare(cities[b].name)) as id (id)}
				<CardChip
					card={{ type: 'City', value: id }}
					{cities}
					toggle
					selected={discardPick === id}
					onclick={() => (discardPick = id)}
				/>
			{/each}
		</div>
	{:else if offer.event === 'Forecast'}
		<p>The top six infection cards will be shown to you so you can put them back in any order.</p>
	{:else}
		<p>The next infection step is skipped completely.</p>
	{/if}
	{#if offer.source === 'Stored'}
		<p class="muted">This card was set aside earlier and leaves the game once played.</p>
	{/if}

	{#snippet actions()}
		<button type="button" class="btn ghost" onclick={onclose}>Cancel</button>
		<button type="button" class="btn primary" disabled={!play} onclick={() => play && onsubmit(play)}>
			{confirmLabel}
		</button>
	{/snippet}
</Modal>

<style>
	.hero {
		display: flex;
		align-items: center;
		gap: 1rem;
		margin-bottom: 0.9rem;
	}

	.hero p {
		margin: 0;
		font-size: 1.02rem;
	}

	.art {
		flex: none;
		width: 5.6rem;
		rotate: -3deg;
	}

	label.field {
		margin-bottom: 0.7rem;
	}

	.note {
		margin: 0 0 0.7rem;
		font-size: 0.9rem;
		color: var(--warn);
	}

	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(5rem, 1fr));
		gap: 0.8rem 0.6rem;
		padding: 0.4rem 0.3rem 0.3rem;
	}
</style>
