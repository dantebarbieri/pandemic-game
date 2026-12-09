<script lang="ts">
	import { EVENT_INFO, ROLE_INFO } from '#lib/game/info.ts';
	import { sortHand } from '#lib/game/actions.ts';
	import { awaitedSeats, seatName } from '#lib/play/seating.ts';
	import type { CityId, MapCity, PlayerView } from '#lib/play/types.ts';
	import CardChip from './CardChip.svelte';

	interface Props {
		view: PlayerView;
		cities: readonly MapCity[];
		names: readonly string[];
		onhover?: (city: CityId | null) => void;
	}

	let { view, cities, names, onhover }: Props = $props();

	const awaited = $derived(awaitedSeats(view.waiting));

	function sortedHand(seat: number) {
		return sortHand(view.players[seat].hand ?? [], (id) => cities[id].color);
	}
</script>

<section class="panel" aria-label="Players">
	<h2>Players</h2>
	<ul>
		{#each view.players as p, seat (seat)}
			{@const role = ROLE_INFO[p.role]}
			<li class:turn={seat === view.turn} class:me={seat === view.viewer}>
				<div class="head">
					<span class="pawn" style:background={role.fill} style:color={role.text} aria-hidden="true">{seat + 1}</span>
					<div class="who">
						<strong>{seatName(names, seat)}</strong>
						<span class="role">{role.name}</span>
					</div>
					<span class="flags">
						{#if seat === view.viewer}<span class="chip">You</span>{/if}
						{#if seat === view.turn && view.waiting.type !== 'Finished'}<span class="chip turn-chip">Turn</span>{/if}
						{#if awaited.includes(seat)}<span class="chip wait-chip">Waiting</span>{/if}
					</span>
				</div>
				<p class="ability">{role.ability}</p>
				<p class="meta">
					At <b>{cities[p.location].name}</b>
					· {p.hand_size} card{p.hand_size === 1 ? '' : 's'}
					{#if p.stored_event}
						· set aside: <span class="chip">★ {EVENT_INFO[p.stored_event].name}</span>
					{/if}
				</p>
				{#if seat !== view.viewer}
					{#if p.hand}
						<div class="cards">
							{#each sortedHand(seat) as card, i (i)}
								<CardChip
									{card}
									{cities}
									compact
									onhover={(on) => onhover?.(on && card.type === 'City' ? card.value : null)}
								/>
							{:else}
								<span class="muted">No cards</span>
							{/each}
						</div>
					{:else}
						<p class="muted hidden-hand">Hand hidden ({p.hand_size} card{p.hand_size === 1 ? '' : 's'})</p>
					{/if}
				{/if}
			</li>
		{/each}
	</ul>
</section>

<style>
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.6rem;
	}

	li {
		border: 1px solid var(--border);
		border-radius: 10px;
		padding: 0.5rem 0.6rem;
		background: var(--bg-elev);
	}

	li.turn {
		border-color: var(--accent);
	}

	li.me {
		background: color-mix(in srgb, var(--accent) 9%, var(--bg-elev));
	}

	.head {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}

	.pawn {
		display: inline-grid;
		place-items: center;
		width: 1.7rem;
		height: 1.7rem;
		border-radius: 50%;
		font-weight: 800;
		font-size: 0.9rem;
		border: 1px solid var(--border);
		flex: none;
	}

	.who {
		display: flex;
		flex-direction: column;
		line-height: 1.15;
		min-width: 0;
		flex: 1;
	}

	.who strong {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.role {
		font-size: 0.8rem;
		color: var(--muted);
	}

	.flags {
		display: flex;
		gap: 0.25rem;
		flex-wrap: wrap;
		justify-content: flex-end;
	}

	.turn-chip {
		background: var(--accent);
		color: var(--accent-ink);
		border-color: var(--accent);
		font-weight: 700;
	}

	.wait-chip {
		border-color: var(--link);
		color: var(--link);
	}

	.ability {
		margin: 0.35rem 0 0.2rem;
		font-size: 0.8rem;
		color: var(--muted);
	}

	.meta {
		margin: 0.2rem 0;
		font-size: 0.86rem;
	}

	.cards {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem;
		margin-top: 0.3rem;
	}

	.hidden-hand {
		margin: 0.2rem 0 0;
		font-size: 0.85rem;
	}
</style>
