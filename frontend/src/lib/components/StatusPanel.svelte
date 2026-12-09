<script lang="ts">
	import { DISEASES, eventName } from '#lib/game/info.ts';
	import { waitingText } from '#lib/play/seating.ts';
	import {
		COLORS,
		CUBES_PER_COLOR,
		INFECTION_RATES,
		MAX_OUTBREAKS,
		type CityId,
		type MapCity,
		type PlayerCard,
		type PlayerView
	} from '#lib/play/types.ts';
	import DiseaseMark from './DiseaseMark.svelte';

	interface Props {
		view: PlayerView;
		cities: readonly MapCity[];
		names: readonly string[];
	}

	let { view, cities, names }: Props = $props();

	const cityName = (id: CityId) => cities[id]?.name ?? `City ${id}`;
	const cardName = (c: PlayerCard) =>
		c.type === 'City' ? cityName(c.value) : c.type === 'Event' ? eventName(c.value) : 'Epidemic';
	const cureLabel = { Uncured: 'Not cured', Cured: 'Cured', Eradicated: 'Eradicated' } as const;
	const epidemicsLeft = $derived(view.epidemics_total - view.epidemics_drawn);
</script>

<section class="panel status" aria-label="Game status">
	<h2>Status</h2>

	<p class="wait" aria-live="polite">{waitingText(view, names)}</p>

	<div class="row">
		<span>Outbreaks</span>
		<ol class="track" aria-label="Outbreak track: {view.outbreaks} of {MAX_OUTBREAKS}">
			{#each Array.from({ length: MAX_OUTBREAKS + 1 }, (_, i) => i) as i (i)}
				<li class:filled={i <= view.outbreaks} class:danger={i === MAX_OUTBREAKS} class:current={i === view.outbreaks}>
					{i}
				</li>
			{/each}
		</ol>
	</div>

	<div class="row">
		<span>Infection rate</span>
		<ol class="track" aria-label="Infection rate {view.infection_rate}, step {view.infection_rate_index + 1} of {INFECTION_RATES.length}">
			{#each INFECTION_RATES as rate, i (i)}
				<li class:current={i === view.infection_rate_index} class:filled={i < view.infection_rate_index}>
					{rate}
				</li>
			{/each}
		</ol>
	</div>

	<div class="row">
		<span>Cures</span>
		<ul class="cures">
			{#each COLORS as color, i (color)}
				<li class={view.cures[i].toLowerCase()}>
					<DiseaseMark {color} size={20} />
					<span>{cureLabel[view.cures[i]]}</span>
				</li>
			{/each}
		</ul>
	</div>

	<div class="row">
		<span>Cube supply</span>
		<ul class="supply">
			{#each COLORS as color, i (color)}
				<li class:low={view.supply[i] <= 4} title="{DISEASES[color].name}: {view.supply[i]} of {CUBES_PER_COLOR} cubes left">
					<DiseaseMark {color} size={16} letter={false} />
					<b>{view.supply[i]}</b>
				</li>
			{/each}
		</ul>
	</div>

	<dl class="decks">
		<div><dt>Player deck</dt><dd>{view.player_deck_size}</dd></div>
		<div><dt>Epidemics</dt><dd>{view.epidemics_drawn}/{view.epidemics_total} <small class="muted">({epidemicsLeft} left)</small></dd></div>
		<div><dt>Infection deck</dt><dd>{view.infection_deck_size}</dd></div>
		<div><dt>Stations</dt><dd>{view.cities.filter((c) => c.station).length}/6</dd></div>
	</dl>

	<details>
		<summary>Infection discard ({view.infection_discard.length})</summary>
		<ul class="chips">
			{#each view.infection_discard as id, i (i)}
				<li class="chip"><DiseaseMark color={cities[id].color} size={13} letter={false} />{cityName(id)}</li>
			{:else}
				<li class="muted">Empty</li>
			{/each}
		</ul>
	</details>
	<details>
		<summary>Removed from the game ({view.infection_removed.length + view.events_removed.length})</summary>
		<ul class="chips">
			{#each view.infection_removed as id, i (i)}
				<li class="chip"><DiseaseMark color={cities[id].color} size={13} letter={false} />{cityName(id)}</li>
			{/each}
			{#each view.events_removed as e, i (i)}
				<li class="chip">★ {eventName(e)}</li>
			{/each}
			{#if view.infection_removed.length + view.events_removed.length === 0}
				<li class="muted">Nothing yet</li>
			{/if}
		</ul>
	</details>
	<details>
		<summary>Player discard ({view.player_discard.length})</summary>
		<ul class="chips">
			{#each view.player_discard as c, i (i)}
				<li class="chip">
					{#if c.type === 'City'}<DiseaseMark color={cities[c.value].color} size={13} letter={false} />{/if}
					{cardName(c)}
				</li>
			{:else}
				<li class="muted">Empty</li>
			{/each}
		</ul>
	</details>
</section>

<style>
	.status {
		display: flex;
		flex-direction: column;
		gap: 0.65rem;
	}

	.wait {
		margin: 0;
		font-weight: 600;
	}

	.row {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
	}

	.row > span {
		font-size: 0.8rem;
		color: var(--muted);
		text-transform: uppercase;
		letter-spacing: 0.05em;
	}

	ol,
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.track {
		display: flex;
		gap: 3px;
	}

	.track li {
		flex: 1;
		text-align: center;
		padding: 0.2rem 0;
		border: 1px solid var(--border);
		border-radius: 5px;
		background: var(--bg-elev);
		font-size: 0.85rem;
		font-weight: 700;
		min-width: 1.5rem;
	}

	.track li.filled {
		background: color-mix(in srgb, var(--bad) 28%, var(--bg-elev));
	}

	.track li.current {
		border-color: var(--accent);
		box-shadow: 0 0 0 2px var(--accent);
		background: var(--accent);
		color: var(--accent-ink);
	}

	.track li.danger:not(.current) {
		border-color: var(--bad);
		color: var(--bad);
	}

	.cures,
	.supply {
		display: grid;
		grid-template-columns: repeat(4, 1fr);
		gap: 0.3rem;
	}

	.cures li,
	.supply li {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 0.15rem;
		padding: 0.3rem 0.1rem;
		border: 1px solid var(--border);
		border-radius: 8px;
		font-size: 0.74rem;
		background: var(--bg-elev);
		text-align: center;
	}

	.cures li.cured {
		border-color: var(--good);
		color: var(--good);
	}

	.cures li.eradicated {
		border-color: var(--good);
		background: color-mix(in srgb, var(--good) 20%, var(--bg-elev));
		color: var(--good);
		font-weight: 700;
	}

	.supply li b {
		font-size: 0.95rem;
	}

	.supply li.low {
		border-color: var(--bad);
		color: var(--bad);
	}

	.decks {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.3rem 0.8rem;
		margin: 0;
	}

	.decks > div {
		display: flex;
		justify-content: space-between;
		gap: 0.5rem;
		font-size: 0.9rem;
	}

	dt {
		color: var(--muted);
	}

	dd {
		margin: 0;
		font-weight: 700;
	}

	details summary {
		cursor: pointer;
		font-size: 0.9rem;
		font-weight: 600;
	}

	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem;
		margin-top: 0.4rem;
		max-height: 9rem;
		overflow: auto;
	}
</style>
