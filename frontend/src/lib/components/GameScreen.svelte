<script lang="ts">
	import type { Snippet } from 'svelte';
	import {
		buildChoices,
		destinationsFor,
		groupLegal,
		movablePawns,
		moveCosts,
		moveOptions,
		shareChoices
	} from '#lib/game/actions.ts';
	import { eventName, roleName } from '#lib/game/info.ts';
	import { highlightCities, type LogBatch, type LogContext } from '#lib/game/log.ts';
	import { commitLockCleared, planControls, type CommitLock } from '#lib/game/plan.ts';
	import { fx } from '#lib/fx/player.svelte.ts';
	import type { SeatBot } from '#lib/play/bot-info.svelte.ts';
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
	import BotBadge from './ui/BotBadge.svelte';
	import Icon from './ui/Icon.svelte';
	import RoleBadge from './ui/RoleBadge.svelte';

	interface Props {
		view: PlayerView;
		cities: MapCity[];
		names: readonly string[];
		/** The bot in each seat, `null` for a human. */
		bots?: readonly (SeatBot | null)[];
		batches: readonly LogBatch[];
		lastEvents: readonly GameEvent[];
		onaction: (action: PlayerAction) => void;
		/** Extra controls above the board (connection state, local seat switcher). */
		toolbar?: Snippet;
		/** Buttons shown inside the game-over panel. */
		gameOver?: Snippet;
		/** The connection is down: the view is the last known state, so nothing can be acted on. */
		stale?: boolean;
	}

	let { view: liveView, cities, names, bots = [], batches, lastEvents, onaction, toolbar, gameOver, stale = false }: Props = $props();

	// While stale, no action is legal, so every control that derives from `legal` disables itself.
	const view = $derived<PlayerView>(stale ? { ...liveView, legal: [], event_offers: [] } : liveView);

	type Dialog =
		| { kind: DialogKind }
		| { kind: 'moveTo'; city: CityId }
		| { kind: 'event'; offer: EventOffer };

	let dialog = $state<Dialog | null>(null);
	let chosenPawn = $state<number | null>(null);
	let hovered = $state<CityId | null>(null);
	/** The event log is long, so phones keep it folded away until asked for. */
	let logOpen = $state(false);

	const ctx: LogContext = $derived({
		city: (id) => cities[id]?.name ?? `city ${id}`,
		seat: (s) => seatName(names, s)
	});

	const groups = $derived(groupLegal(view.legal));

	/** Set when End turn is pressed; keeps Undo/Reset locked until the commit has fully played out. */
	let commit = $state.raw<CommitLock | null>(null);
	const plan = $derived(planControls(view, groups, ctx, commit !== null));
	$effect(() => {
		if (commit && commitLockCleared(commit, view, groups, fx.busy)) commit = null;
	});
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
		if (action.type === 'EndActions') commit = { view, turn: view.turn_number };
		else if (commit && (action.type === 'Undo' || action.type === 'Reset')) return;
		dialog = null;
		onaction(action);
	}

	function onKey(e: KeyboardEvent) {
		if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || e.key.toLowerCase() !== 'z') return;
		const t = e.target as HTMLElement | null;
		if (t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName))) return;
		if (activeDialog || groups.canApprove || groups.canDecline || groups.forecastOrder) return;
		if (typeof document !== 'undefined' && document.querySelector('dialog[open], [role="dialog"]')) return;
		if (!plan.show || plan.undoReason) return;
		e.preventDefault();
		submit({ type: 'Undo' });
	}

	function pickCity(id: CityId) {
		const opts = destinations.get(id);
		if (!opts || opts.length === 0) return;
		if (opts.length === 1) submit(opts[0].action);
		else dialog = { kind: 'moveTo', city: id };
	}

	function pickCosts(id: CityId): CityId[] {
		return moveCosts(destinations.get(id) ?? [], view.players[pawn].location);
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
		const costs = pickCosts(id).map((c) => cities[c].name);
		const pay = costs.length ? `, discard ${costs.join(' or ')}` : '';
		return `${cities[id].name}: move there (${[...new Set(kinds)].map((k) => word[k]).join(' or ')}${pay})`;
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

<svelte:window onkeydown={onKey} />

<div class="game" class:stale data-stale={stale ? 'true' : undefined}>
	<header class="turnbar" class:over={view.waiting.type === 'Finished'} aria-label="Turn">
		{#if view.waiting.type !== 'Finished'}
			<RoleBadge role={turnPlayer.role} size={42} seat={view.turn + 1} />
		{:else}
			<span class="over-mark" aria-hidden="true"><Icon name="end" size={20} /></span>
		{/if}
		<div class="who">
			<span class="turn-line">
				<span class="chip turn-n">Turn {view.turn_number}</span>
				{#if view.waiting.type !== 'Finished'}
					{#key view.turn}
						{#if bots[view.turn]}<BotBadge name={seatName(names, view.turn)} bot={bots[view.turn]!} />{/if}
					{/key}
				{/if}
			</span>
			<strong>
				{view.waiting.type === 'Finished'
					? 'Game over'
					: `${seatName(names, view.turn)} (${roleName(turnPlayer.role)})`}
			</strong>
		</div>
		{#if view.waiting.type !== 'Finished'}
			<span class="left muted">
				<span class="pips" aria-hidden="true">
					{#each Array.from({ length: 4 }, (_, i) => i) as i (i)}
						<span class="pip" class:on={i < view.actions_left}></span>
					{/each}
				</span>
				{view.actions_left} action{view.actions_left === 1 ? '' : 's'} left
			</span>
		{/if}
		<span class="spacer"></span>
		{#if view.viewer === null}
			<span class="chip"><Icon name="eye" size={13} /> Watching</span>
		{:else}
			<span class="chip you">You: {seatName(names, view.viewer)}</span>
		{/if}
		{#if toolbar}<span class="tools">{@render toolbar()}</span>{/if}
		{#if stale}
			<p class="stale-label" data-testid="stale-label">
				<Icon name="clock" size={14} /> Last known state. Actions are paused until the connection returns.
			</p>
		{/if}
	</header>

	<div class="main">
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
						{#if bots[p]}<BotBadge name={seatName(names, p)} bot={bots[p]} plain />{/if}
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
			{pickCosts}
			onpick={pickCity}
			{highlights}
			emphasis={hovered}
			{lastEvents}
		/>

		<ActionBar
			{view}
			{groups}
			{plan}
			{cities}
			{names}
			{ctx}
			onaction={submit}
			onopen={open}
			onevent={(offer) => (dialog = { kind: 'event', offer })}
		/>
	</div>

	<div class="players">
		<PlayersPanel {view} {cities} {names} {bots} onhover={(c) => (hovered = c)} />
	</div>
	</div>

	<div class="side">
		<div class="hand">
			<HandPanel {view} {cities} onhover={(c) => (hovered = c)} />
		</div>
		<div class="status">
			<StatusPanel {view} {cities} {names} />
		</div>
		<div class="log" class:folded={!logOpen}>
			<button
				type="button"
				class="btn small log-toggle"
				aria-expanded={logOpen}
				aria-controls="event-log-panel"
				onclick={() => (logOpen = !logOpen)}
			>
				{logOpen ? 'Hide the log' : 'Show the log'}
			</button>
			<div id="event-log-panel" class="log-body">
				<EventLog {batches} {cities} {names} />
			</div>
		</div>
	</div>
</div>

{#if (groups.canApprove || groups.canDecline) && view.pending}
	<ConsentDialog
		pending={view.pending}
		{ctx}
		{names}
		canApprove={groups.canApprove}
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
			{bots}
			{view}
			target={pawn}
			city={activeDialog.kind === 'moveTo' ? activeDialog.city : null}
			onpick={submit}
			onclose={() => (dialog = null)}
		/>
	{:else if activeDialog.kind === 'build'}
		<ChoiceDialog
			title="Build a research station"
			icon="build"
			choices={buildList}
			onpick={submit}
			onclose={() => (dialog = null)}
		/>
	{:else if activeDialog.kind === 'share'}
		<ChoiceDialog
			title="Share knowledge"
			icon="share"
			intro="Exchange a city card with a player who is in the same city."
			choices={shareList}
			onpick={submit}
			onclose={() => (dialog = null)}
		/>
	{:else if activeDialog.kind === 'takeEvent'}
		<ChoiceDialog
			title="Set aside an event"
			icon="event"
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
			{bots}
			onsubmit={(play) => submit({ type: 'PlayEvent', play, source: offer.source })}
			onclose={() => (dialog = null)}
		/>
	{/if}
{/if}

<style>
	.stale-label {
		flex: 1 0 100%;
		margin: 0;
		font-size: 0.86rem;
		font-weight: 700;
		color: var(--warn);
	}

	.game.stale .board,
	.game.stale .side,
	.game.stale .players {
		filter: grayscale(0.55) brightness(0.82);
	}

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
		padding: 0.55rem 0.9rem;
		background: linear-gradient(180deg, color-mix(in srgb, white 5%, var(--panel)), var(--panel));
		border: 1px solid var(--border);
		border-radius: var(--radius);
		box-shadow:
			inset 0 1px 0 var(--hairline-hi),
			var(--shadow-sm);
	}

	.who {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 0.15rem;
		min-width: 0;
	}

	.who strong {
		font-family: var(--font-display);
		font-size: 1.12rem;
		font-weight: 650;
		line-height: 1.15;
	}

	.turn-line {
		display: flex;
		align-items: center;
		gap: 0.4rem;
	}

	.turn-n {
		font-size: 0.72rem;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		padding: 0.05rem 0.5rem;
	}

	.left {
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
		font-size: 0.88rem;
	}

	.pips {
		display: inline-flex;
		gap: 0.2rem;
	}

	.pip {
		width: 0.7rem;
		height: 0.7rem;
		border-radius: 50%;
		border: 1.5px solid color-mix(in srgb, var(--accent) 70%, var(--border));
		transition: background 0.2s var(--ease);
	}

	.pip.on {
		background: var(--accent);
		border-color: var(--accent-hi);
	}

	.spacer {
		flex: 1 1 0;
	}

	.over-mark {
		display: inline-grid;
		place-items: center;
		width: 2.6rem;
		height: 2.6rem;
		border-radius: 50%;
		background: var(--bg-elev);
		border: 1px solid var(--border-strong);
		color: var(--muted);
	}

	.tools {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
		min-width: 0;
		max-width: 100%;
	}

	.main,
	.side {
		display: contents;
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

	.log-toggle {
		width: 100%;
		justify-content: center;
	}

	.log.folded .log-body {
		display: none;
	}

	.log-body {
		margin-top: 0.6rem;
	}

	@media (max-width: 639px) {
		.turnbar {
			padding: 0.5rem 0.7rem;
			gap: 0.35rem 0.6rem;
		}

		.tools {
			flex: 1 1 100%;
		}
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
				'main side';
		}

		.main,
		.side {
			display: grid;
			grid-template-columns: minmax(0, 1fr);
			gap: 0.8rem;
			align-content: start;
			grid-area: main;
			min-width: 0;
		}

		.side {
			grid-area: side;
		}

		.board,
		.hand,
		.status,
		.players,
		.log {
			grid-area: auto;
		}

		.log-toggle {
			display: none;
		}

		.log.folded .log-body {
			display: block;
		}

		.log-body {
			margin-top: 0;
		}
	}
</style>
