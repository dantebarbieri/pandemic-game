<script lang="ts">
	import { untrack } from 'svelte';
	import type { IconName } from '#lib/art/icons.ts';
	import { DISEASES } from '#lib/game/info.ts';
	import { moveLabel, type MoveOption } from '#lib/game/actions.ts';
	import type { SeatBot } from '#lib/play/bot-info.svelte.ts';
	import { seatName } from '#lib/play/seating.ts';
	import type { CityId, MapCity, PlayerAction, PlayerView } from '#lib/play/types.ts';
	import DiseaseMark from './DiseaseMark.svelte';
	import Modal from './Modal.svelte';
	import Icon from './ui/Icon.svelte';

	interface Props {
		options: readonly MoveOption[];
		cities: readonly MapCity[];
		names: readonly string[];
		/** The bot in each seat, `null` for a human. */
		bots?: readonly (SeatBot | null)[];
		view: PlayerView;
		/** Pawn to start with (the viewer's own by default). */
		target: number;
		/** Restrict the list to one destination (the chooser opened from the map). */
		city?: CityId | null;
		onpick: (action: PlayerAction) => void;
		onclose: () => void;
	}

	let { options, cities, names, bots = [], view, target, city = null, onpick, onclose }: Props = $props();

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

	const kindIcon: Record<string, IconName> = {
		Drive: 'move',
		Shuttle: 'station',
		Join: 'users',
		Direct: 'plane',
		Charter: 'plane',
		OpsExpert: 'plane'
	};
</script>

<Modal title={city === null ? 'Move a pawn' : `Get to ${cities[city].name}`} {onclose}>
	{#snippet lead()}
		<span class="lead-ic"><Icon name="move" size={20} /></span>
	{/snippet}
	<p class="from muted"><Icon name="pin" size={14} /> Starting from <b>{cities[from].name}</b></p>
	{#if pawns.length > 1 && city === null}
		<label class="field">
			Pawn
			<select bind:value={pawn}>
				{#each pawns as p (p)}
					<option value={p}>
						{seatName(names, p)}{p === view.viewer ? ' (you)' : ''}{bots[p] ? ' · Bot' : ''}, in {cities[view.players[p].location].name}
					</option>
				{/each}
			</select>
		</label>
	{/if}
	{#if needsConsent}
		<p class="note"><Icon name="warn" size={15} /> {seatName(names, pawn)} has to approve before this pawn moves.</p>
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
				{#if city === null}
					<strong class="city"><DiseaseMark color={cities[id].color} size={16} /> {cities[id].name}</strong>
				{/if}
				<div class="kinds">
					{#each opts as o, i (i)}
						{@const label = moveLabel(o.mv, from)}
						<button type="button" class="btn small" onclick={() => onpick(o.action)}>
							<Icon name={kindIcon[o.mv.type] ?? 'move'} size={15} />
							{label.title}
							{#if label.cost !== null}
								<span class="cost">
									<span
										class="card-ic"
										style:background={DISEASES[cities[label.cost].color].cssVar}
										aria-hidden="true"
									></span>
									discard {cities[label.cost].name}
								</span>
							{/if}
						</button>
					{/each}
				</div>
			</li>
		{/each}
	</ul>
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

	.from {
		display: flex;
		align-items: center;
		gap: 0.35rem;
		margin: 0 0 0.8rem;
		font-size: 0.9rem;
	}

	.note {
		display: flex;
		align-items: center;
		gap: 0.4rem;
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
		padding-bottom: 0.55rem;
		border-bottom: 1px solid var(--hairline);
	}

	li:last-child {
		border-bottom: 0;
	}

	.city {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		min-width: 10rem;
		font-family: var(--font-display);
		font-weight: 650;
	}

	.kinds {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.cost {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		font-weight: 400;
		color: var(--muted);
	}

	.card-ic {
		display: inline-block;
		width: 0.6rem;
		height: 0.85rem;
		border-radius: 2px;
		box-shadow: 0 0 0 1px color-mix(in srgb, var(--fg) 35%, transparent);
	}
</style>
