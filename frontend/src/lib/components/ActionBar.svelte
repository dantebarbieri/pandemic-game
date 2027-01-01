<script module lang="ts">
	export type DialogKind = 'move' | 'build' | 'share' | 'cure' | 'takeEvent';
</script>

<script lang="ts">
	import type { LegalGroups } from '#lib/game/actions.ts';
	import { describeAction } from '#lib/game/describe.ts';
	import type { PlanControls } from '#lib/game/plan.ts';
	import { DISEASES, EVENT_INFO, colorIndex, diseaseName } from '#lib/game/info.ts';
	import type { LogContext } from '#lib/game/log.ts';
	import type { IconName } from '#lib/art/icons.ts';
	import { seatName, waitingText } from '#lib/play/seating.ts';
	import {
		HAND_LIMIT,
		type Color,
		type EventOffer,
		type MapCity,
		type PlayerAction,
		type PlayerView
	} from '#lib/play/types.ts';
	import CardChip from './CardChip.svelte';
	import DiseaseMark from './DiseaseMark.svelte';
	import ActionButton from './ui/ActionButton.svelte';
	import Icon from './ui/Icon.svelte';

	interface Props {
		view: PlayerView;
		groups: LegalGroups;
		plan: PlanControls;
		cities: readonly MapCity[];
		names: readonly string[];
		ctx: LogContext;
		onaction: (action: PlayerAction) => void;
		onopen: (kind: DialogKind) => void;
		onevent: (offer: EventOffer) => void;
	}

	let { view, groups, plan, cities, names, ctx, onaction, onopen, onevent }: Props = $props();

	const me = $derived(view.viewer !== null ? view.players[view.viewer] : null);
	const waiting = $derived(view.waiting);
	const hasTurnActions = $derived(
		groups.moves.length +
			groups.builds.length +
			groups.treats.length +
			groups.shares.length +
			groups.cures.length +
			groups.takeEvents.length >
			0 || (waiting.type === 'Actions' && groups.canEnd)
	);
	// Grayed-out actions (with reasons) only make sense while it is my turn and I can still act.
	const showBlocked = $derived(
		view.viewer !== null &&
			waiting.type === 'Actions' &&
			waiting.player === view.viewer &&
			view.actions_left > 0
	);

	let discardPick = $state<number | null>(null);
	const discardCards = $derived(groups.discards.map((d) => d.card));
	$effect(() => {
		if (discardPick !== null && discardPick >= discardCards.length) discardPick = null;
	});

	let blockedNote = $state('');
	let announce = $state('');
	let confirmReset = $state(false);
	let confirmBtn = $state<HTMLButtonElement>();
	let keepBtn = $state<HTMLButtonElement>();
	let planEl = $state<HTMLDivElement>();

	let confirmEnd = $state(false);
	let keepEndBtn = $state<HTMLButtonElement>();
	// Ending early forfeits the unused actions; a claimed victory ends the game anyway.
	const endNeedsConfirm = $derived(
		!plan.victory && waiting.type === 'Actions' && view.actions_left > 0
	);

	$effect(() => {
		if (confirmReset && keepBtn) keepBtn.focus();
	});
	$effect(() => {
		if (confirmEnd && keepEndBtn) keepEndBtn.focus();
	});
	$effect(() => {
		// The plan changed under the open confirmation (a teammate acted, the lock arrived): drop it.
		void view.legal;
		confirmReset = false;
		confirmEnd = false;
	});

	function doEnd() {
		confirmEnd = false;
		announce = plan.victory ? 'Victory claimed.' : 'Turn ended.';
		onaction({ type: 'EndActions' });
	}

	function doReset() {
		confirmReset = false;
		planEl?.focus();
		announce = 'Turn reset.';
		onaction({ type: 'Reset' });
	}
	$effect(() => {
		// Any change in whose turn it is, or in the legal options, clears an old explanation.
		void view.legal;
		blockedNote = '';
	});

	function cubesHere(color: Color): number {
		return me ? view.cities[me.location].cubes[colorIndex(color)] : 0;
	}

	const requestText = $derived(view.pending ? describeAction(view.pending.action, ctx) : '');

	const buildReason = $derived(
		me && view.cities[me.location].station
			? 'This city already has a research station.'
			: 'Building here needs the card for this city in your hand.'
	);
	const cureReason = $derived(
		`Discovering a cure needs a research station in your city and ${me?.role === 'Scientist' ? 'four' : 'five'} cards of one color.`
	);
	const note = (reason: string) => (blockedNote = reason);
</script>

{#snippet eventButtons()}
	{#each view.event_offers as offer (offer.event + offer.source)}
		<ActionButton
			variant="event"
			icon="event"
			srPrefix="★ "
			label="Play {EVENT_INFO[offer.event].name}{offer.source === 'Stored' ? ' (set aside)' : ''}"
			title={EVENT_INFO[offer.event].short}
			onclick={() => onevent(offer)}
		/>
	{/each}
{/snippet}

{#snippet banner(icon: IconName, tone: 'mine' | 'wait' | 'alert' | 'info')}
	<span class="bn {tone}"><Icon name={icon} size={18} /></span>
{/snippet}

<section class="bar" class:mine={hasTurnActions && !!me} aria-label="Actions">
	{#if view.viewer === null}
		<p class="line">
			{@render banner('eye', 'info')}
			<span class="msg muted">You are watching this game.</span>
		</p>
	{:else if waiting.type === 'Finished'}
		<p class="line">
			{@render banner('end', 'info')}
			<span class="msg muted">The game is over.</span>
		</p>
	{:else if groups.forecastOrder}
		<p class="line">
			{@render banner('eye', 'alert')}
			<span class="msg">Reorder the Forecast cards in the dialog to continue.</span>
		</p>
	{:else if view.pending && groups.canCancel}
		<p class="line" aria-live="polite">
			{@render banner('hourglass', 'wait')}
			<span class="msg">
				Waiting for <strong>{seatName(names, view.pending.responder)}</strong> to answer: {requestText}.
			</span>
		</p>
		<div class="buttons">
			<ActionButton label="Withdraw request" icon="x" onclick={() => onaction({ type: 'CancelRequest' })} />
		</div>
	{:else if groups.canApprove || groups.canDecline}
		<p class="line" aria-live="polite">
			{@render banner('shield', 'alert')}
			<span class="msg">Answer the approval request to continue.</span>
		</p>
	{:else if waiting.type === 'Discard' && waiting.player === view.viewer}
		<p class="line" aria-live="polite">
			{@render banner('trash', 'alert')}
			<span class="msg">
				You hold more than {HAND_LIMIT} cards. Choose one to discard, or play an event first.
			</span>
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
			<ActionButton
				variant="danger"
				icon="trash"
				label="Discard selected card"
				reason={discardPick === null ? 'Pick one of the cards above first.' : null}
				onclick={() => {
					if (discardPick !== null) onaction({ type: 'Discard', card: discardCards[discardPick] });
					discardPick = null;
				}}
			/>
			{@render eventButtons()}
		</div>
	{:else if waiting.type === 'Window' && groups.canPassWindow}
		<p class="line" aria-live="polite">
			{@render banner('hourglass', 'alert')}
			<span class="msg">
				{waiting.kind === 'EpidemicIntensify'
					? 'An epidemic is about to intensify. You may play Resilient Population first.'
					: 'The infection step is next. Play an event card now, or pass.'}
			</span>
		</p>
		<div class="buttons">
			{@render eventButtons()}
			<ActionButton variant="primary" icon="check" label="Pass" onclick={() => onaction({ type: 'PassWindow' })} />
		</div>
	{:else if hasTurnActions}
		<div class="head">
			<p class="left" aria-live="polite">
				<span class="pips" role="img" aria-label="{view.actions_left} of 4 actions left">
					{#each Array.from({ length: 4 }, (_, i) => i) as i (i)}
						<span class="pip" class:on={i < view.actions_left}></span>
					{/each}
				</span>
				<span class="n">{view.actions_left} action{view.actions_left === 1 ? '' : 's'} left</span>
			</p>
			{#if groups.moves.length}
				<p class="tip muted"><Icon name="pin" size={14} /> Tip: click a highlighted city on the map to travel there.</p>
			{/if}
		</div>
		<div class="buttons">
			{#if groups.moves.length}
				<ActionButton icon="move" label="Move…" onclick={() => onopen('move')} />
			{/if}
			{#if groups.builds.length}
				<ActionButton
					icon="build"
					label="Build station"
					onclick={() => (groups.builds.length === 1 ? onaction(groups.builds[0]) : onopen('build'))}
				/>
			{:else if showBlocked}
				<ActionButton icon="build" label="Build station" reason={buildReason} onblocked={note} />
			{/if}
			{#each groups.treats as treat (treat.color)}
				{@const n = cubesHere(treat.color)}
				<ActionButton
					label="Treat"
					badge={n > 0 ? n : null}
					name="Treat {diseaseName(treat.color)} ({n} cube{n === 1 ? '' : 's'} here)"
					edge={DISEASES[treat.color].cssVar}
					onclick={() => onaction(treat)}
				>
					{#snippet lead()}<DiseaseMark color={treat.color} size={20} />{/snippet}
				</ActionButton>
			{:else}
				{#if showBlocked}
					<ActionButton
						icon="treat"
						label="Treat disease"
						reason="There are no disease cubes in this city."
						onblocked={note}
					/>
				{/if}
			{/each}
			{#if groups.shares.length}
				<ActionButton icon="share" label="Share knowledge…" onclick={() => onopen('share')} />
			{:else if showBlocked}
				<ActionButton
					icon="share"
					label="Share knowledge…"
					reason="Another player has to be in your city, and one of you needs that city's card."
					onblocked={note}
				/>
			{/if}
			{#if groups.cures.length}
				<ActionButton icon="cure" label="Discover cure…" onclick={() => onopen('cure')} />
			{:else if showBlocked}
				<ActionButton icon="cure" label="Discover cure…" reason={cureReason} onblocked={note} />
			{/if}
			{#if groups.takeEvents.length}
				<ActionButton icon="event" label="Set aside an event…" onclick={() => onopen('takeEvent')} />
			{/if}
			{@render eventButtons()}
		</div>
		{#if blockedNote}
			<p class="why" role="status"><Icon name="info" size={15} /> {blockedNote}</p>
		{/if}
	{:else}
		<p class="line" aria-live="polite">
			{@render banner('hourglass', 'wait')}
			<span class="msg">
				<strong>{waitingText(view, names)}</strong>
				<span class="muted"> Nothing for you to do right now.</span>
			</span>
		</p>
		{#if view.event_offers.length}
			<div class="buttons">{@render eventButtons()}</div>
		{/if}
	{/if}

	{#if plan.show}
		<div class="plan" class:victory={plan.victory} data-testid="plan-panel" tabindex="-1" bind:this={planEl}>
			<p class="caption" data-testid="plan-caption">
				<Icon name={plan.victory ? 'cure' : 'info'} size={15} />
				{#if plan.victory}
					All four cures are found. Claim victory ends the game, with no further draws.
				{:else}
					Planning: steps can be undone until End turn is pressed, unless a Forecast locks them first.
				{/if}
			</p>
			<div class="buttons">
				{#if plan.canEnd}
					<ActionButton
						variant="primary"
						icon={plan.victory ? 'cure' : 'end'}
						label={plan.endLabel}
						onclick={() => {
							if (endNeedsConfirm) {
								confirmReset = false;
								confirmEnd = true;
							} else doEnd();
						}}
					/>
				{/if}
				<ActionButton
					icon="undo"
					label={plan.undoLabel}
					reason={plan.undoReason}
					onclick={() => {
						announce = `Took back the last step. ${plan.undoLabel.replace(/^Undo: /, '')}.`;
						onaction({ type: 'Undo' });
					}}
				/>
				<ActionButton
					icon="reset"
					label={plan.resetLabel}
					reason={plan.resetReason}
					onclick={() => {
						confirmEnd = false;
						confirmReset = true;
					}}
				/>
			</div>
			{#if confirmEnd && plan.canEnd && endNeedsConfirm}
				<div class="confirm" role="group" aria-label="Confirm end turn" data-testid="confirm-end">
					<span class="q">
						End turn with {view.actions_left}
						{view.actions_left === 1 ? 'action' : 'actions'} left?
					</span>
					<button type="button" class="btn danger" onclick={doEnd}>End anyway</button>
					<button type="button" class="btn" bind:this={keepEndBtn} onclick={() => (confirmEnd = false)}>
						Keep playing
					</button>
				</div>
			{/if}
			{#if confirmReset && !plan.resetReason}
				<div class="confirm" role="group" aria-label="Confirm reset">
					<span class="q">Reset turn?</span>
					<button type="button" class="btn" bind:this={keepBtn} onclick={() => (confirmReset = false)}>
						Keep plan
					</button>
					<button type="button" class="btn danger" bind:this={confirmBtn} onclick={doReset}>Confirm</button>
				</div>
			{/if}
			{#if plan.undoReason || plan.resetReason}
				<p class="why" data-testid="plan-reasons">
					<Icon name="info" size={15} />
					<span>
						{#if plan.undoReason && plan.undoReason === plan.resetReason}
							Undo and Reset unavailable: {plan.undoReason}
						{:else}
							{#if plan.undoReason}<span>Undo unavailable: {plan.undoReason}</span>{/if}
							{#if plan.resetReason}<span>Reset unavailable: {plan.resetReason}</span>{/if}
						{/if}
					</span>
				</p>
			{/if}
			{#if plan.barrierNote}
				<p class="muted note" data-testid="plan-barrier">{plan.barrierNote}</p>
			{/if}
		</div>
	{/if}
	<p class="sr-only" role="status" aria-live="polite">{announce}</p>
</section>

<style>
	.bar {
		position: relative;
		display: grid;
		gap: 0.7rem;
		padding: 0.8rem 0.95rem;
		background: linear-gradient(180deg, color-mix(in srgb, white 4.5%, var(--panel)), var(--panel) 45%);
		border: 1px solid var(--border);
		border-radius: var(--radius);
		box-shadow:
			inset 0 1px 0 var(--hairline-hi),
			var(--shadow-sm);
	}

	.bar.mine {
		border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
		box-shadow:
			inset 0 1px 0 var(--hairline-hi),
			var(--shadow-sm),
			0 0 0 1px color-mix(in srgb, var(--accent) 14%, transparent);
	}

	.bar p {
		margin: 0;
	}

	.line {
		display: flex;
		align-items: center;
		gap: 0.7rem;
		font-weight: 600;
	}

	.msg {
		line-height: 1.35;
	}

	.bn {
		display: inline-grid;
		place-items: center;
		flex: none;
		width: 2.2rem;
		height: 2.2rem;
		border-radius: 50%;
		background: color-mix(in srgb, var(--muted) 16%, var(--bg-elev));
		color: var(--muted);
	}

	.bn.alert {
		background: color-mix(in srgb, var(--accent) 24%, var(--bg-elev));
		color: var(--accent-text);
		box-shadow: 0 0 0 0 color-mix(in srgb, var(--accent) 50%, transparent);
		animation: pulse-ring 2.4s ease-out infinite;
	}

	.bn.wait {
		color: var(--link);
		background: color-mix(in srgb, var(--link) 14%, var(--bg-elev));
	}

	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0.3rem 1rem;
	}

	.left {
		display: inline-flex;
		align-items: center;
		gap: 0.65rem;
		font-weight: 750;
	}

	.n {
		font-family: var(--font-display);
		font-size: 1.1rem;
	}

	.pips {
		display: inline-flex;
		gap: 0.3rem;
	}

	.pip {
		width: 1.05rem;
		height: 1.05rem;
		border-radius: 50%;
		border: 2px solid color-mix(in srgb, var(--accent) 70%, var(--border));
		background: transparent;
		transition:
			background 0.25s var(--ease),
			box-shadow 0.25s var(--ease),
			transform 0.25s var(--ease-spring);
	}

	.pip.on {
		background: radial-gradient(circle at 35% 30%, var(--accent-hi), var(--accent) 70%);
		border-color: var(--accent-hi);
		box-shadow: 0 0 8px color-mix(in srgb, var(--accent) 55%, transparent);
	}

	.tip {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		font-size: 0.82rem;
	}

	.buttons,
	.cards {
		display: flex;
		flex-wrap: wrap;
		gap: 0.55rem;
	}

	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(4.4rem, 5.2rem));
		gap: 0.6rem;
		padding: 0.35rem 0.2rem 0.2rem;
	}

	.why {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		padding: 0.45rem 0.7rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--warn) 12%, var(--bg-elev));
		border: 1px solid color-mix(in srgb, var(--warn) 40%, var(--border));
		font-size: 0.88rem;
	}

	.why :global(svg) {
		flex: none;
		color: var(--warn);
	}

	.plan {
		display: grid;
		gap: 0.55rem;
		padding-top: 0.6rem;
		border-top: 1px dashed var(--border-strong);
		outline: none;
	}

	.caption {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.86rem;
		font-weight: 650;
		color: var(--muted);
	}

	.plan.victory .caption {
		color: var(--good, var(--accent-text));
	}

	.confirm {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.55rem;
		padding: 0.5rem 0.7rem;
		border-radius: var(--radius-sm);
		border: 1px solid color-mix(in srgb, var(--bad) 55%, var(--border));
		background: color-mix(in srgb, var(--bad) 10%, var(--bg-elev));
	}

	.confirm .q {
		font-weight: 750;
	}

	.confirm .btn {
		min-height: 2.75rem;
	}

	.why span > span {
		display: block;
	}

	.note {
		font-size: 0.84rem;
		line-height: 1.35;
	}
</style>
