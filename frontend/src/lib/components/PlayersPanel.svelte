<script lang="ts">
	import { EVENT_INFO, ROLE_INFO } from '#lib/game/info.ts';
	import { sortHand } from '#lib/game/actions.ts';
	import { marksText, missedPreference } from '#lib/game/role-choice.ts';
	import type { SeatBot } from '#lib/play/bot-info.svelte.ts';
	import { awaitedSeats, seatName } from '#lib/play/seating.ts';
	import type { CityId, MapCity, PlayerView } from '#lib/play/types.ts';
	import CardChip from './CardChip.svelte';
	import BotBadge from './ui/BotBadge.svelte';
	import Icon from './ui/Icon.svelte';
	import RoleBadge from './ui/RoleBadge.svelte';

	interface Props {
		view: PlayerView;
		cities: readonly MapCity[];
		names: readonly string[];
		/** The bot in each seat, `null` for a human. */
		bots?: readonly (SeatBot | null)[];
		onhover?: (city: CityId | null) => void;
	}

	let { view, cities, names, bots = [], onhover }: Props = $props();

	const awaited = $derived(awaitedSeats(view.waiting));

	function sortedHand(seat: number) {
		return sortHand(view.players[seat].hand, (id) => cities[id].color);
	}
</script>

<section class="panel" aria-label="Players">
	<h2>Players</h2>
	<ul>
		{#each view.players as p, seat (seat)}
			{@const role = ROLE_INFO[p.role]}
			{@const bot = bots[seat]}
			<li class:turn={seat === view.turn && view.waiting.type !== 'Finished'} class:me={seat === view.viewer} style:--role={role.fill}>
				<div class="head">
					<RoleBadge role={p.role} size={38} seat={seat + 1} />
					<div class="who">
						<span class="nm">
							<strong>{seatName(names, seat)}</strong>
							{#if bot}<BotBadge name={seatName(names, seat)} {bot} />{/if}
						</span>
						<span class="role">{role.name}</span>
					</div>
					<span class="flags">
						{#if seat === view.viewer}<span class="chip">You</span>{/if}
						{#if seat === view.turn && view.waiting.type !== 'Finished'}<span class="chip turn-chip">Turn</span>{/if}
						{#if awaited.includes(seat)}<span class="chip wait-chip">Waiting</span>{/if}
						{#if missedPreference(p)}
							<span class="chip missed" data-testid="missed-role" title={`Marked: ${marksText(p.role_preferences ?? [])}`}>Not a marked role</span>
						{/if}
					</span>
				</div>
				<p class="ability">{role.ability}</p>
				<p class="meta">
					<span class="where"><Icon name="pin" size={14} /> <b>{cities[p.location].name}</b></span>
					<span class="count"><Icon name="cards" size={14} /> {p.hand_size} card{p.hand_size === 1 ? '' : 's'}</span>
					{#if p.stored_event}
						<span class="chip stored"><Icon name="event" size={12} /> {EVENT_INFO[p.stored_event].name} <span class="sr-only">(set aside)</span></span>
					{/if}
				</p>
				{#if seat !== view.viewer}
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
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 22rem), 1fr));
		align-items: start;
		gap: 0.6rem;
	}

	li {
		position: relative;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		padding: 0.6rem 0.7rem 0.6rem 0.85rem;
		background: linear-gradient(180deg, color-mix(in srgb, white 3%, var(--bg-elev)), var(--bg-elev));
		box-shadow: inset 0 1px 0 var(--hairline);
		transition:
			border-color 0.2s var(--ease),
			box-shadow 0.2s var(--ease);
		overflow: hidden;
	}

	/* a role-colored spine on the left edge */
	li::before {
		content: '';
		position: absolute;
		inset: 0 auto 0 0;
		width: 4px;
		background: var(--role);
		opacity: 0.85;
	}

	li.turn {
		border-color: color-mix(in srgb, var(--accent) 70%, var(--border));
		box-shadow:
			inset 0 1px 0 var(--hairline-hi),
			0 0 0 1px color-mix(in srgb, var(--accent) 22%, transparent),
			0 0 18px -6px color-mix(in srgb, var(--accent) 60%, transparent);
	}

	li.me {
		background: linear-gradient(
			180deg,
			color-mix(in srgb, var(--accent) 11%, var(--bg-elev)),
			color-mix(in srgb, var(--accent) 6%, var(--bg-elev))
		);
	}

	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.6rem;
	}

	.who {
		display: flex;
		flex-direction: column;
		line-height: 1.15;
		min-width: 0;
		/* The flags go below when a name would get less than this. */
		flex: 1 1 6.5rem;
	}

	.nm {
		/* The card clips at its top edge, so the badge's touch target reaches further down. */
		--hit-shift: -0.25rem;
		display: flex;
		align-items: center;
		gap: 0.4rem;
		min-width: 0;
	}

	.who strong {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: 1rem;
	}

	.role {
		font-family: var(--font-display);
		font-size: 0.86rem;
		color: var(--muted);
	}

	.flags {
		display: flex;
		gap: 0.25rem;
		flex-wrap: wrap;
		justify-content: flex-end;
		margin-left: auto;
	}

	.turn-chip {
		background: var(--accent);
		color: var(--accent-ink);
		border-color: var(--accent);
		font-weight: 750;
	}

	.wait-chip {
		border-color: var(--link);
		color: var(--link);
	}

	.ability {
		margin: 0.5rem 0 0.35rem;
		font-size: 0.8rem;
		line-height: 1.4;
		color: var(--muted);
	}

	.meta {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.25rem 0.8rem;
		margin: 0.2rem 0;
		font-size: 0.86rem;
	}

	.where,
	.count {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
	}

	.where :global(svg),
	.count :global(svg) {
		color: var(--muted);
	}

	.stored {
		gap: 0.25rem;
		border-style: dashed;
	}

	.cards {
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem;
		margin-top: 0.45rem;
	}


	.chip.missed {
		color: var(--warn);
		border-color: var(--warn);
	}
</style>
