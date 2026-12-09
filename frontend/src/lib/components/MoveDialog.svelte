<script lang="ts">
	import { untrack } from 'svelte';
	import { moveLabel, type MoveOption } from '#lib/game/actions.ts';
	import { seatName } from '#lib/play/seating.ts';
	import type { CityId, MapCity, PlayerAction, PlayerView } from '#lib/play/types.ts';
	import Modal from './Modal.svelte';

	interface Props {
		options: readonly MoveOption[];
		cities: readonly MapCity[];
		names: readonly string[];
		view: PlayerView;
		/** Pawn to start with (the viewer's own by default). */
		target: number;
		/** Restrict the list to one destination (the chooser opened from the map). */
		city?: CityId | null;
		onpick: (action: PlayerAction) => void;
		onclose: () => void;
	}

	let { options, cities, names, view, target, city = null, onpick, onclose }: Props = $props();

	let pawn = $state(untrack(() => target));
	let filter = $state('');

	const pawns = $derived([...new Set(options.map((o) => o.target))].sort((a, b) => a - b));
	const shown = $derived(
		options.filter(
			(o) =>
				o.target === pawn &&
				(city === null || o.mv.to === city) &&
				(filter.trim() === '' || cities[o.mv.to].name.toLowerCase().includes(filter.trim().toLowerCase()))
		)
	);
	const byCity = $derived.by(() => {
		const map = new Map<CityId, MoveOption[]>();
		for (const o of shown) {
			const list = map.get(o.mv.to);
			if (list) list.push(o);
			else map.set(o.mv.to, [o]);
		}
		return [...map.entries()].sort((a, b) => cities[a[0]].name.localeCompare(cities[b[0]].name));
	});
	const from = $derived(view.players[pawn]?.location ?? 0);
	const needsConsent = $derived(view.viewer !== null && pawn !== view.viewer);
</script>

<Modal title={city === null ? 'Move a pawn' : `Get to ${cities[city].name}`} {onclose}>
	{#if pawns.length > 1 && city === null}
		<label class="field">
			Pawn
			<select bind:value={pawn}>
				{#each pawns as p (p)}
					<option value={p}>
						{seatName(names, p)}{p === view.viewer ? ' (you)' : ''}, in {cities[view.players[p].location].name}
					</option>
				{/each}
			</select>
		</label>
	{/if}
	{#if needsConsent}
		<p class="note">
			{seatName(names, pawn)} has to approve before this pawn moves.
		</p>
	{/if}
	{#if city === null}
		<label class="field">
			Find a city
			<input type="search" bind:value={filter} placeholder="Type to filter" autocomplete="off" />
		</label>
	{/if}
	{#if byCity.length === 0}
		<p class="muted">No move matches.</p>
	{/if}
	<ul class="list">
		{#each byCity as [id, opts] (id)}
			<li>
				{#if city === null}<strong class="city">{cities[id].name}</strong>{/if}
				<div class="kinds">
					{#each opts as o, i (i)}
						{@const label = moveLabel(o.mv, from)}
						<button type="button" class="btn small" onclick={() => onpick(o.action)}>
							{label.title}
							{#if label.cost !== null}
								<span class="cost">discard {cities[label.cost].name}</span>
							{/if}
						</button>
					{/each}
				</div>
			</li>
		{/each}
	</ul>
</Modal>

<style>
	.note {
		margin: 0.5rem 0;
		font-size: 0.9rem;
		color: var(--warn);
	}

	.list {
		list-style: none;
		margin: 0.7rem 0 0;
		padding: 0;
		display: grid;
		gap: 0.5rem;
	}

	li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem 0.8rem;
		padding-bottom: 0.5rem;
		border-bottom: 1px solid var(--border);
	}

	.city {
		min-width: 9rem;
	}

	.kinds {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.cost {
		font-weight: 400;
		color: var(--muted);
	}
</style>
