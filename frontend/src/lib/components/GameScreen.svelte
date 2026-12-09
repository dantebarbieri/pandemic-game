<script lang="ts">
	import type { Snippet } from 'svelte';
	import {
		buildChoices,
		destinationsFor,
		groupLegal,
		movablePawns,
		moveOptions,
		shareChoices
	} from '#lib/game/actions.ts';
	import { eventName, roleName } from '#lib/game/info.ts';
	import { highlightCities, type LogBatch, type LogContext } from '#lib/game/log.ts';
	import { seatName } from '#lib/play/seating.ts';
	import type {
		CityId,
		EventOffer,
		GameEvent,
		MapCity,
		PlayerAction,
		PlayerView
	} from '#lib/play/types.ts';
	import ActionBar, { type DialogKind } from './ActionBar.svelte';
	import ChoiceDialog, { type Choice } from './ChoiceDialog.svelte';
	import ConsentDialog from './ConsentDialog.svelte';
	import CureDialog from './CureDialog.svelte';
	import EventDialog from './EventDialog.svelte';
	import EventLog from './EventLog.svelte';
	import ForecastDialog from './ForecastDialog.svelte';
	import GameMap from './GameMap.svelte';
	import GameOver from './GameOver.svelte';
	import HandPanel from './HandPanel.svelte';
	import MoveDialog from './MoveDialog.svelte';
	import PlayersPanel from './PlayersPanel.svelte';
	import StatusPanel from './StatusPanel.svelte';

	interface Props {
		view: PlayerView;
		cities: MapCity[];
		names: readonly string[];
		batches: readonly LogBatch[];
		lastEvents: readonly GameEvent[];
		onaction: (action: PlayerAction) => void;
		/** Extra controls above the board (connection state, local seat switcher). */
		toolbar?: Snippet;
		/** Buttons shown inside the game-over panel. */
		gameOver?: Snippet;
	}

	let { view, cities, names, batches, lastEvents, onaction, toolbar, gameOver }: Props = $props();

	type Dialog =
		| { kind: DialogKind }
		| { kind: 'moveTo'; city: CityId }
		| { kind: 'event'; offer: EventOffer };

	let dialog = $state<Dialog | null>(null);
	let chosenPawn = $state<number | null>(null);
	let hovered = $state<CityId | null>(null);

	const ctx: LogContext = $derived({
		city: (id) => cities[id]?.name ?? `city ${id}`,
		seat: (s) => seatName(names, s)
	});

	const groups = $derived(groupLegal(view.legal));
	const viewerHand = $derived(view.viewer !== null ? view.players[view.viewer].hand : null);
	const options = $derived(moveOptions(groups.moves, viewerHand));
	const pawns = $derived(movablePawns(groups.moves));
	const pawn = $derived(
		chosenPawn !== null && pawns.includes(chosenPawn)
			? chosenPawn
			: view.viewer !== null && pawns.includes(view.viewer)
				? view.viewer
				: (pawns[0] ?? 0)
	);
	const destinations = $derived(destinationsFor(options, pawn));
	const selectable = $derived(new Set(destinations.keys()));
	const highlights = $derived(highlightCities(lastEvents));
	const turnPlayer = $derived(view.players[view.turn]);

	// Dialogs close by themselves once the action they belong to is no longer legal.
	const activeDialog = $derived.by((): Dialog | null => {
		const d = dialog;
		if (!d) return null;
		switch (d.kind) {
			case 'move':
			case 'moveTo':
				return groups.moves.length ? d : null;
			case 'build':
				return groups.builds.length ? d : null;
			case 'share':
				return groups.shares.length ? d : null;
			case 'cure':
				return groups.cures.length ? d : null;
			case 'takeEvent':
				return groups.takeEvents.length ? d : null;
			case 'event': {
				const offer = d.offer;
				return view.event_offers.some((o) => o.event === offer.event && o.source === offer.source)
					? d
					: null;
			}
		}
	});

	$effect(() => {
		if (dialog && !activeDialog) dialog = null;
	});

	function submit(action: PlayerAction) {
		dialog = null;
		onaction(action);
	}

	function pickCity(id: CityId) {
		const opts = destinations.get(id);
		if (!opts || opts.length === 0) return;
		if (opts.length === 1) submit(opts[0].action);
		else dialog = { kind: 'moveTo', city: id };
	}

	function pickLabel(id: CityId): string {
		const kinds = (destinations.get(id) ?? []).map((o) => o.mv.type);
		const word: Record<string, string> = {
			Drive: 'drive',
			Direct: 'direct flight',
			Charter: 'charter flight',
			Shuttle: 'shuttle',
			OpsExpert: 'operations flight',
			Join: 'join'
		};
		return `${cities[id].name}: move there (${[...new Set(kinds)].map((k) => word[k]).join(' or ')})`;
	}

	const buildList = $derived.by((): Choice[] => {
		const { plain, relocations } = buildChoices(groups.builds);
		const list: Choice[] = [];
		if (plain) list.push({ label: 'Build a new station', action: plain });
		for (const r of relocations) {
			if (r.remove_from === null) continue;
			list.push({
				label: `Move the station from ${cities[r.remove_from].name}`,
				detail: 'All six stations are in use.',
				action: r
			});
		}
		return list;
	});

	const shareList = $derived.by((): Choice[] =>
		view.viewer === null
			? []
			: shareChoices(groups.shares, view.viewer).map((c) => {
					const city = cities[c.action.city].name;
					const partner = seatName(names, c.partner);
					return {
						label:
							c.direction === 'give' ? `Give ${city} to ${partner}` : `Take ${city} from ${partner}`,
						detail: `${partner} has to approve.`,
						action: c.action
					};
				})
	);

	const takeList = $derived(
		groups.takeEvents.map(
			(a): Choice => ({ label: `Set aside ${eventName(a.event)}`, action: a })
		)
	);

	function open(kind: DialogKind) {
		dialog = { kind };
	}
</script>

<div class="game">
	<header class="turnbar" aria-label="Turn">
		<span class="chip">Turn {view.turn_number}</span>
		<strong>
			{view.waiting.type === 'Finished'
				? 'Game over'
				: `${seatName(names, view.turn)} (${roleName(turnPlayer.role)})`}
		</strong>
		{#if view.waiting.type !== 'Finished'}
			<span class="muted">{view.actions_left} action{view.actions_left === 1 ? '' : 's'} left</span>
		{/if}
		{#if view.viewer === null}
			<span class="chip">Watching</span>
		{:else}
			<span class="chip">You: {seatName(names, view.viewer)}</span>
		{/if}
		{#if toolbar}<span class="tools">{@render toolbar()}</span>{/if}
	</header>

	<div class="board">
		{#if view.outcome}
			<GameOver outcome={view.outcome} {view}>
				{#if gameOver}{@render gameOver()}{/if}
			</GameOver>
		{/if}

		{#if pawns.length > 1}
			<div class="pawns" role="group" aria-label="Pawn to move">
				<span class="muted">Pawn to move:</span>
				{#each pawns as p (p)}
					<button type="button" class="btn small" aria-pressed={p === pawn} onclick={() => (chosenPawn = p)}>
						{seatName(names, p)}{p === view.viewer ? ' (you)' : ''}
					</button>
				{/each}
			</div>
		{/if}

		<GameMap
			{cities}
			{view}
			{names}
			{selectable}
			{pickLabel}
			onpick={pickCity}
			{highlights}
			emphasis={hovered}
		/>

		<ActionBar
			{view}
			{groups}
			{cities}
			{names}
			{ctx}
			onaction={submit}
			onopen={open}
			onevent={(offer) => (dialog = { kind: 'event', offer })}
		/>
	</div>

	<div class="hand">
		<HandPanel {view} {cities} onhover={(c) => (hovered = c)} />
	</div>
	<div class="status">
		<StatusPanel {view} {cities} {names} />
	</div>
	<div class="players">
		<PlayersPanel {view} {cities} {names} onhover={(c) => (hovered = c)} />
	</div>
	<div class="log">
		<EventLog {batches} {cities} {names} />
	</div>
</div>

{#if groups.canApprove && view.pending}
	<ConsentDialog
		pending={view.pending}
		{ctx}
		{names}
		onapprove={() => onaction({ type: 'Approve' })}
		ondecline={() => onaction({ type: 'Decline' })}
	/>
{/if}

{#if groups.forecastOrder && view.forecast}
	{#key view.forecast.join(',')}
		<ForecastDialog
			cards={view.forecast}
			{cities}
			onsubmit={(order) => onaction({ type: 'ForecastOrder', order })}
		/>
	{/key}
{/if}

{#if activeDialog}
	{#if activeDialog.kind === 'move' || activeDialog.kind === 'moveTo'}
		<MoveDialog
			{options}
			{cities}
			{names}
			{view}
			target={pawn}
			city={activeDialog.kind === 'moveTo' ? activeDialog.city : null}
			onpick={submit}
			onclose={() => (dialog = null)}
		/>
	{:else if activeDialog.kind === 'build'}
		<ChoiceDialog
			title="Build a research station"
			choices={buildList}
			onpick={submit}
			onclose={() => (dialog = null)}
		/>
	{:else if activeDialog.kind === 'share'}
		<ChoiceDialog
			title="Share knowledge"
			intro="Exchange a city card with a player who is in the same city."
			choices={shareList}
			onpick={submit}
			onclose={() => (dialog = null)}
		/>
	{:else if activeDialog.kind === 'takeEvent'}
		<ChoiceDialog
			title="Set aside an event"
			intro="Take an event card out of the player discard pile. It leaves the game once you play it."
			choices={takeList}
			onpick={submit}
			onclose={() => (dialog = null)}
		/>
	{:else if activeDialog.kind === 'cure'}
		<CureDialog cures={groups.cures} {cities} onsubmit={submit} onclose={() => (dialog = null)} />
	{:else if activeDialog.kind === 'event'}
		{@const offer = activeDialog.offer}
		<EventDialog
			{offer}
			{view}
			{cities}
			{names}
			onsubmit={(play) => submit({ type: 'PlayEvent', play, source: offer.source })}
			onclose={() => (dialog = null)}
		/>
	{/if}
{/if}

<style>
	.game {
		display: grid;
		gap: 0.8rem;
		grid-template-columns: minmax(0, 1fr);
		grid-template-areas:
			'turn'
			'board'
			'hand'
			'status'
			'players'
			'log';
		align-items: start;
	}

	.turnbar {
		grid-area: turn;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem 0.8rem;
		padding: 0.5rem 0.8rem;
		background: var(--panel);
		border: 1px solid var(--border);
		border-radius: var(--radius);
	}

	.tools {
		margin-left: auto;
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
	}

	.board {
		grid-area: board;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.7rem;
		min-width: 0;
	}

	.game > :global(*) {
		min-width: 0;
	}

	.hand {
		grid-area: hand;
	}

	.status {
		grid-area: status;
	}

	.players {
		grid-area: players;
	}

	.log {
		grid-area: log;
	}

	.pawns {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem;
	}

	@media (min-width: 1020px) {
		.game {
			grid-template-columns: minmax(0, 1fr) 22rem;
			grid-template-areas:
				'turn turn'
				'board hand'
				'board status'
				'board players'
				'board log';
		}

		.log {
			max-height: 28rem;
			overflow: auto;
		}
	}
</style>
