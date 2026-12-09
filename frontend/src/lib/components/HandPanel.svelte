<script lang="ts">
	import { ROLE_INFO } from '#lib/game/info.ts';
	import { sortHand } from '#lib/game/actions.ts';
	import { HAND_LIMIT } from '#lib/play/types.ts';
	import type { CityId, MapCity, PlayerView } from '#lib/play/types.ts';
	import CardChip from './CardChip.svelte';
	import Icon from './ui/Icon.svelte';
	import RoleBadge from './ui/RoleBadge.svelte';

	interface Props {
		view: PlayerView;
		cities: readonly MapCity[];
		onhover?: (city: CityId | null) => void;
		/** In pass-and-play, the seat on screen may also be a non-active player. */
		label?: string;
	}

	let { view, cities, onhover, label = 'Your hand' }: Props = $props();

	const me = $derived(view.viewer !== null ? view.players[view.viewer] : null);
	const role = $derived(me ? ROLE_INFO[me.role] : null);
	const hand = $derived(sortHand(me?.hand ?? [], (id) => cities[id].color));
	const size = $derived(me?.hand_size ?? 0);
	const over = $derived(size > HAND_LIMIT);
	const slots = $derived(Math.max(HAND_LIMIT, size));
	const mustDiscard = $derived(view.waiting.type === 'Discard' && view.waiting.player === view.viewer);

	/** A gentle fan: the middle of the hand sits flat, the edges lean out. */
	const tilt = (i: number) => {
		const mid = (hand.length - 1) / 2;
		return Math.max(-3, Math.min(3, (i - mid) * 0.9));
	};
</script>

<section class="panel hand" class:over aria-label={label}>
	<h2>{label}</h2>
	{#if !me || !role}
		<p class="muted empty">
			You are watching this game. Hands are only shown when the room uses open hands.
		</p>
	{:else}
		<header class="who" title={role.ability}>
			<RoleBadge role={me.role} size={42} labelled />
			<div class="id">
				<strong class="display">{role.name}</strong>
				<span class="tag">{role.tagline}</span>
			</div>
			<div class="limit" class:over>
				<span class="n num" aria-label="{size} of {HAND_LIMIT} cards">
					<b>{size}</b><span>/{HAND_LIMIT}</span>
				</span>
				<span class="slots" aria-hidden="true">
					{#each Array.from({ length: slots }, (_, i) => i) as i (i)}
						<i class:full={i < size} class:extra={i >= HAND_LIMIT}></i>
					{/each}
				</span>
			</div>
		</header>

		{#if over || mustDiscard}
			<p class="alert" role="status">
				<Icon name="warn" size={16} />
				<span>
					{#if over}
						{size - HAND_LIMIT === 1 ? 'One card' : `${size - HAND_LIMIT} cards`} over the limit: discard
						{size - HAND_LIMIT === 1 ? 'it' : 'them'} or play an event.
					{:else}
						Discard needed.
					{/if}
				</span>
			</p>
		{/if}

		{#if hand.length}
			<div class="cards">
				{#each hand as card, i (i)}
					<CardChip
						{card}
						{cities}
						tilt={tilt(i)}
						onhover={(on) => onhover?.(on && card.type === 'City' ? card.value : null)}
					/>
				{/each}
			</div>
		{:else}
			<p class="empty muted">
				<Icon name="cards" size={22} />
				<span>No cards in hand yet.</span>
			</p>
		{/if}

		{#if me.stored_event}
			<div class="stored">
				<span class="lbl">
					<Icon name="event" size={14} />
					Set aside
				</span>
				<CardChip card={{ type: 'Event', value: me.stored_event }} {cities} size="mini" />
			</div>
		{/if}
	{/if}
</section>

<style>
	.hand.over {
		border-color: color-mix(in srgb, var(--bad) 65%, var(--border));
		box-shadow:
			inset 0 1px 0 var(--hairline-hi),
			0 0 0 1px color-mix(in srgb, var(--bad) 40%, transparent),
			0 0 28px -8px color-mix(in srgb, var(--bad) 55%, transparent);
	}

	.who {
		display: flex;
		align-items: center;
		gap: 0.65rem;
		margin-bottom: 0.7rem;
	}

	.id {
		display: flex;
		flex-direction: column;
		min-width: 0;
		flex: 1;
		line-height: 1.2;
	}

	.id strong {
		font-size: 1.08rem;
		font-weight: 650;
		color: var(--fg-strong);
	}

	.tag {
		font-size: 0.78rem;
		color: var(--muted);
	}

	.limit {
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		gap: 0.25rem;
		flex: none;
	}

	.n {
		font-family: var(--font-display);
		font-size: 0.95rem;
		color: var(--muted);
		line-height: 1;
	}

	.n b {
		font-size: 1.35rem;
		color: var(--fg-strong);
		font-weight: 700;
	}

	.limit.over .n b {
		color: var(--bad);
	}

	.slots {
		display: inline-flex;
		gap: 3px;
	}

	.slots i {
		width: 0.5rem;
		height: 0.78rem;
		border-radius: 2px;
		border: 1px solid var(--border-strong);
		background: var(--bg-elev);
		transition: background 0.2s;
	}

	.slots i.full {
		background: linear-gradient(180deg, var(--accent-hi), var(--accent));
		border-color: var(--accent-lo);
	}

	.slots i.extra {
		border-color: var(--bad);
	}

	.slots i.extra.full {
		background: var(--bad);
	}

	.alert {
		display: flex;
		align-items: flex-start;
		gap: 0.5rem;
		margin: 0 0 0.7rem;
		padding: 0.45rem 0.65rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--bad) 14%, var(--panel));
		border: 1px solid color-mix(in srgb, var(--bad) 55%, var(--border));
		color: var(--bad);
		font-size: 0.86rem;
		font-weight: 650;
		line-height: 1.3;
	}

	.alert :global(.icon) {
		margin-top: 0.1rem;
	}

	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(4.6rem, 1fr));
		gap: 0.55rem 0.4rem;
		padding: 0.35rem 0.1rem 0.5rem;
	}

	.empty {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		margin: 0;
		padding: 0.9rem;
		border: 1px dashed var(--border-strong);
		border-radius: var(--radius-sm);
		font-size: 0.9rem;
	}

	.stored {
		display: flex;
		align-items: center;
		gap: 0.7rem;
		margin-top: 0.5rem;
		padding-top: 0.6rem;
		border-top: 1px solid var(--hairline);
	}

	.lbl {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		font-size: 0.74rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--accent-text);
	}
</style>
