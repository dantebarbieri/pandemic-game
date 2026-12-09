<script module lang="ts">
	export type DialogKind = 'move' | 'build' | 'share' | 'cure' | 'takeEvent';
</script>

<script lang="ts">
	import type { LegalGroups } from '#lib/game/actions.ts';
	import { describeAction } from '#lib/game/describe.ts';
	import { DISEASES, EVENT_INFO, colorIndex, diseaseName } from '#lib/game/info.ts';
	import type { LogContext } from '#lib/game/log.ts';
	import { seatName } from '#lib/play/seating.ts';
	import type { Color, EventOffer, MapCity, PlayerAction, PlayerView } from '#lib/play/types.ts';
	import CardChip from './CardChip.svelte';
	import DiseaseMark from './DiseaseMark.svelte';

	interface Props {
		view: PlayerView;
		groups: LegalGroups;
		cities: readonly MapCity[];
		names: readonly string[];
		ctx: LogContext;
		onaction: (action: PlayerAction) => void;
		onopen: (kind: DialogKind) => void;
		onevent: (offer: EventOffer) => void;
	}

	let { view, groups, cities, names, ctx, onaction, onopen, onevent }: Props = $props();

	const me = $derived(view.viewer !== null ? view.players[view.viewer] : null);
	const waiting = $derived(view.waiting);
	const hasTurnActions = $derived(
		groups.moves.length +
			groups.builds.length +
			groups.treats.length +
			groups.shares.length +
			groups.cures.length +
			groups.takeEvents.length >
			0 || (waiting.type === 'Actions' && groups.canEndActions)
	);

	let discardPick = $state<number | null>(null);
	const discardCards = $derived(groups.discards.map((d) => d.card));
	$effect(() => {
		if (discardPick !== null && discardPick >= discardCards.length) discardPick = null;
	});

	function cubesHere(color: Color): number {
		return me ? view.cities[me.location].cubes[colorIndex(color)] : 0;
	}

	const requestText = $derived(view.pending ? describeAction(view.pending.action, ctx) : '');
</script>

{#snippet eventButtons()}
	{#each view.event_offers as offer (offer.event + offer.source)}
		<button type="button" class="btn event" onclick={() => onevent(offer)} title={EVENT_INFO[offer.event].short}>
			★ Play {EVENT_INFO[offer.event].name}{offer.source === 'Stored' ? ' (set aside)' : ''}
		</button>
	{/each}
{/snippet}

<section class="bar" aria-label="Actions">
	{#if view.viewer === null}
		<p class="muted">You are watching this game.</p>
	{:else if waiting.type === 'Finished'}
		<p class="muted">The game is over.</p>
	{:else if groups.forecastOrder}
		<p>Reorder the Forecast cards in the dialog to continue.</p>
	{:else if view.pending && groups.canCancel}
		<p class="status" aria-live="polite">
			Waiting for <strong>{seatName(names, view.pending.responder)}</strong> to answer: {requestText}.
		</p>
		<div class="buttons">
			<button type="button" class="btn" onclick={() => onaction({ type: 'CancelRequest' })}>
				Withdraw request
			</button>
		</div>
	{:else if groups.canApprove}
		<p class="status" aria-live="polite">Answer the approval request to continue.</p>
	{:else if waiting.type === 'Discard' && waiting.player === view.viewer}
		<p class="status" aria-live="polite">
			You hold more than seven cards. Choose one to discard, or play an event first.
		</p>
		<div class="cards">
			{#each discardCards as card, i (i)}
				<CardChip
					{card}
					{cities}
					toggle
					selected={discardPick === i}
					onclick={() => (discardPick = discardPick === i ? null : i)}
				/>
			{/each}
		</div>
		<div class="buttons">
			<button
				type="button"
				class="btn danger"
				disabled={discardPick === null}
				onclick={() => {
					if (discardPick !== null) onaction({ type: 'Discard', card: discardCards[discardPick] });
					discardPick = null;
				}}
			>
				Discard selected card
			</button>
			{@render eventButtons()}
		</div>
	{:else if waiting.type === 'Window' && groups.canPassWindow}
		<p class="status" aria-live="polite">
			{waiting.kind === 'EpidemicIntensify'
				? 'An epidemic is about to intensify. You may play Resilient Population first.'
				: 'The infection step is next. Play an event card now, or pass.'}
		</p>
		<div class="buttons">
			{@render eventButtons()}
			<button type="button" class="btn primary" onclick={() => onaction({ type: 'PassWindow' })}>Pass</button>
		</div>
	{:else if hasTurnActions}
		<p class="status">
			<span class="pips" role="img" aria-label="{view.actions_left} actions left">
				{#each Array.from({ length: 4 }, (_, i) => i) as i (i)}
					<span class="pip" class:on={i < view.actions_left}></span>
				{/each}
			</span>
			{view.actions_left} action{view.actions_left === 1 ? '' : 's'} left
		</p>
		<div class="buttons">
			{#if groups.moves.length}
				<button type="button" class="btn" onclick={() => onopen('move')}>Move…</button>
			{/if}
			{#if groups.builds.length}
				<button
					type="button"
					class="btn"
					onclick={() => (groups.builds.length === 1 ? onaction(groups.builds[0]) : onopen('build'))}
				>
					Build station
				</button>
			{/if}
			{#each groups.treats as treat (treat.color)}
				{@const n = cubesHere(treat.color)}
				<button
					type="button"
					class="btn"
					onclick={() => onaction(treat)}
					aria-label="Treat {diseaseName(treat.color)} ({n} cube{n === 1 ? '' : 's'} here)"
					style:border-color={DISEASES[treat.color].cssVar}
				>
					<DiseaseMark color={treat.color} size={16} />
					Treat{n > 0 ? ` (${n})` : ''}
				</button>
			{/each}
			{#if groups.shares.length}
				<button type="button" class="btn" onclick={() => onopen('share')}>Share knowledge…</button>
			{/if}
			{#if groups.cures.length}
				<button type="button" class="btn" onclick={() => onopen('cure')}>Discover cure…</button>
			{/if}
			{#if groups.takeEvents.length}
				<button type="button" class="btn" onclick={() => onopen('takeEvent')}>Set aside an event…</button>
			{/if}
			{@render eventButtons()}
			{#if groups.canEndActions}
				<button
					type="button"
					class="btn"
					class:primary={view.actions_left === 0}
					onclick={() => onaction({ type: 'EndActions' })}
				>
					{view.actions_left === 0 ? 'Continue to draw cards' : 'End actions early'}
				</button>
			{/if}
		</div>
		<p class="hint muted">Tip: click a highlighted city on the map to travel there.</p>
	{:else}
		<p class="muted" aria-live="polite">Nothing for you to do right now.</p>
		{#if view.event_offers.length}
			<div class="buttons">{@render eventButtons()}</div>
		{/if}
	{/if}
</section>

<style>
	.bar {
		background: var(--panel);
		border: 1px solid var(--border);
		border-radius: var(--radius);
		padding: 0.7rem 0.9rem;
		display: grid;
		gap: 0.6rem;
	}

	.bar p {
		margin: 0;
	}

	.status {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
		font-weight: 600;
	}

	.buttons,
	.cards {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.event {
		border-style: dashed;
	}

	.pips {
		display: inline-flex;
		gap: 0.25rem;
	}

	.pip {
		width: 0.8rem;
		height: 0.8rem;
		border-radius: 50%;
		border: 2px solid var(--accent);
	}

	.pip.on {
		background: var(--accent);
	}

	.hint {
		font-size: 0.85rem;
	}
</style>
