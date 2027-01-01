<script lang="ts">
	import { DISEASES } from '#lib/game/info.ts';
	import { waitingText } from '#lib/play/seating.ts';
	import {
		COLORS,
		CUBES_PER_COLOR,
		INFECTION_RATES,
		MAX_OUTBREAKS,
		MAX_STATIONS,
		type MapCity,
		type PlayerCard,
		type PlayerView
	} from '#lib/play/types.ts';
	import PileDialog from './cards/PileDialog.svelte';
	import DiseaseMark from './DiseaseMark.svelte';
	import Icon from './ui/Icon.svelte';
	import PileButton from './ui/PileButton.svelte';
	import Vial from './ui/Vial.svelte';

	interface Props {
		view: PlayerView;
		cities: readonly MapCity[];
		names: readonly string[];
	}

	let { view, cities, names }: Props = $props();

	const cureLabel = { Uncured: 'Not cured', Cured: 'Cured', Eradicated: 'Eradicated' } as const;
	const epidemicsLeft = $derived(view.epidemics_total - view.epidemics_drawn);
	const stations = $derived(view.cities.filter((c) => c.station).length);
	const outbreakSteps = Array.from({ length: MAX_OUTBREAKS + 1 }, (_, i) => i);
	const cubeSlots = Array.from({ length: CUBES_PER_COLOR }, (_, i) => i);

	type Pile = 'player' | 'infection' | 'removed';
	let open = $state<Pile | null>(null);

	const infectionCards = $derived(
		view.infection_discard.map((value): PlayerCard => ({ type: 'City', value }))
	);
	const removedCards = $derived<PlayerCard[]>([
		...view.infection_removed.map((value): PlayerCard => ({ type: 'City', value })),
		...view.events_removed.map((value): PlayerCard => ({ type: 'Event', value }))
	]);

	function topOf(cards: readonly PlayerCard[]) {
		const last = cards[cards.length - 1];
		return {
			color: last?.type === 'City' ? (cities[last.value]?.color ?? null) : null,
			event: last?.type === 'Event'
		};
	}
	const playerTop = $derived(topOf(view.player_discard));
	const infectionTop = $derived(topOf(infectionCards));
</script>

<section class="panel status" aria-label="Game status">
	<h2>Status</h2>

	<p class="wait" aria-live="polite">
		<Icon name={view.waiting.type === 'Finished' ? 'end' : 'clock'} size={16} />
		<span>{waitingText(view, names)}</span>
	</p>

	<div class="block">
		<div class="head">
			<h3>Outbreaks</h3>
			<span class="val" class:hot={view.outbreaks >= 6}>
				<b>{view.outbreaks}</b>/{MAX_OUTBREAKS}
				{#if view.outbreaks >= 6}<span class="flag"><Icon name="warn" size={12} /> Danger</span>{/if}
			</span>
		</div>
		<ol class="outbreaks" aria-label="Outbreak track: {view.outbreaks} of {MAX_OUTBREAKS}">
			{#each outbreakSteps as i (i)}
				<li
					class:reached={i > 0 && i <= view.outbreaks}
					class:current={i === view.outbreaks}
					class:skull={i === MAX_OUTBREAKS}
					aria-current={i === view.outbreaks ? 'step' : undefined}
				>
					{#if i === MAX_OUTBREAKS}
						<Icon name="skull" size={16} stroke={2} />
						<span class="sr-only">8, game is lost here</span>
					{:else}
						{i}
					{/if}
				</li>
			{/each}
		</ol>
	</div>

	<div class="block">
		<div class="head">
			<h3>Infection rate</h3>
			<span class="val"><b>{view.infection_rate}</b> per turn</span>
		</div>
		<ol
			class="rate"
			style="--i:{view.infection_rate_index}"
			aria-label="Infection rate {view.infection_rate}, step {view.infection_rate_index + 1} of {INFECTION_RATES.length}"
		>
			<li class="slider" aria-hidden="true"></li>
			{#each INFECTION_RATES as rate, i (i)}
				<li
					class:current={i === view.infection_rate_index}
					class:passed={i < view.infection_rate_index}
					aria-current={i === view.infection_rate_index ? 'step' : undefined}
				>
					{rate}
				</li>
			{/each}
		</ol>
	</div>

	<div class="block">
		<div class="head"><h3>Cures</h3></div>
		<ul class="cures">
			{#each COLORS as color, i (color)}
				<li class={view.cures[i].toLowerCase()}>
					<Vial {color} status={view.cures[i]} size={52} />
					<span class="who"><DiseaseMark {color} size={14} />{DISEASES[color].name}</span>
					<span class="st">{cureLabel[view.cures[i]]}</span>
				</li>
			{/each}
		</ul>
	</div>

	<div class="block">
		<div class="head"><h3>Cube supply</h3></div>
		<ul class="supply">
			{#each COLORS as color, i (color)}
				{@const left = view.supply[i]}
				<li
					class:low={left <= 4}
					style="--hi:{DISEASES[color].hi};--lo:{DISEASES[color].lo}"
					title="{DISEASES[color].name}: {left} of {CUBES_PER_COLOR} cubes left"
				>
					<DiseaseMark {color} size={18} />
					<span
						class="pips"
						role="img"
						aria-label="{DISEASES[color].name}: {left} of {CUBES_PER_COLOR} cubes left{left <= 4 ? ', supply is low' : ''}"
					>
						{#each cubeSlots as k (k)}<i class:on={k < left}></i>{/each}
					</span>
					<span class="cnt">
						<b>{left}</b>
						{#if left <= 4}<span class="flag"><Icon name="warn" size={11} />Low</span>{/if}
					</span>
				</li>
			{/each}
		</ul>
	</div>

	<ul class="decks">
		<li title="Cards left in the player deck">
			<Icon name="cards" size={17} />
			<span class="k">Player deck</span>
			<b>{view.player_deck_size}</b>
		</li>
		<li title="Cards left in the infection deck">
			<Icon name="virus" size={17} />
			<span class="k">Infection deck</span>
			<b>{view.infection_deck_size}</b>
		</li>
		<li title="Epidemic cards drawn so far: {view.epidemics_drawn} of {view.epidemics_total}, {epidemicsLeft} still in the deck">
			<Icon name="skull" size={17} />
			<span class="k">Epidemics</span>
			<b>{view.epidemics_drawn}/{view.epidemics_total}</b>
		</li>
		<li title="Research stations built: {stations} of {MAX_STATIONS}">
			<Icon name="station" size={17} />
			<span class="k">Stations</span>
			<b>{stations}/{MAX_STATIONS}</b>
		</li>
	</ul>

	<div class="block">
		<div class="head"><h3>Piles</h3></div>
		<div class="piles">
			<PileButton
				label="Player discard"
				tone="player"
				count={view.player_discard.length}
				topColor={playerTop.color}
				topEvent={playerTop.event}
				onclick={() => (open = 'player')}
			/>
			<PileButton
				label="Infection discard"
				tone="infection"
				count={view.infection_discard.length}
				topColor={infectionTop.color}
				onclick={() => (open = 'infection')}
			/>
			<PileButton
				label="Out of the game"
				tone="removed"
				count={removedCards.length}
				onclick={() => (open = 'removed')}
			/>
		</div>
	</div>
</section>

{#if open === 'player'}
	<PileDialog
		title="Player discard"
		cards={view.player_discard}
		{cities}
		note="Cards that were played or discarded. Event cards can come back through the Contingency Planner."
		emptyText="No player cards have been discarded yet."
		onclose={() => (open = null)}
	/>
{:else if open === 'infection'}
	<PileDialog
		title="Infection discard"
		cards={infectionCards}
		{cities}
		note="Cities that were infected recently. After an epidemic these return to the top of the infection deck."
		emptyText="The infection discard is empty."
		onclose={() => (open = null)}
	/>
{:else if open === 'removed'}
	<PileDialog
		title="Out of the game"
		cards={removedCards}
		{cities}
		note="Infection cards and events that were removed for good."
		emptyText="Nothing has left the game yet."
		onclose={() => (open = null)}
	/>
{/if}

<style>
	.status {
		display: flex;
		flex-direction: column;
		gap: 0.85rem;
	}

	.status > :global(h2) {
		margin-bottom: 0;
	}

	.wait {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		margin: 0;
		padding: 0.5rem 0.7rem;
		border-radius: var(--radius-sm);
		border: 1px solid color-mix(in srgb, var(--accent) 35%, var(--border));
		background: color-mix(in srgb, var(--accent) 9%, var(--bg-elev));
		font-weight: 650;
		font-size: 0.92rem;
		line-height: 1.3;
	}

	.wait :global(svg) {
		flex: none;
		color: var(--accent-text);
	}

	ol,
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.block {
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
	}

	.head {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 0.5rem;
	}

	.head h3 {
		margin: 0;
		font-family: var(--font);
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--muted);
	}

	.val {
		display: inline-flex;
		align-items: baseline;
		gap: 0.3rem;
		font-size: 0.82rem;
		color: var(--muted);
	}

	.val b {
		font-family: var(--font-display);
		font-size: 1.15rem;
		color: var(--fg-strong);
	}

	.val.hot b {
		color: var(--bad);
	}

	.flag {
		display: inline-flex;
		align-items: center;
		gap: 0.2rem;
		padding: 0 0.4rem;
		border-radius: 999px;
		background: color-mix(in srgb, var(--bad) 18%, transparent);
		color: var(--bad);
		font-size: 0.68rem;
		font-weight: 800;
		letter-spacing: 0.06em;
		text-transform: uppercase;
	}

	/* outbreak track: nine medallions joined by a rail */
	.outbreaks {
		position: relative;
		display: flex;
		justify-content: space-between;
		gap: 2px;
		padding: 0.15rem 0;
	}

	.outbreaks::before {
		content: '';
		position: absolute;
		left: 4%;
		right: 4%;
		top: 50%;
		height: 3px;
		translate: 0 -50%;
		border-radius: 2px;
		background: var(--border);
	}

	.outbreaks li {
		position: relative;
		flex: 1 1 0;
		max-width: 1.85rem;
		aspect-ratio: 1;
		display: grid;
		place-items: center;
		border-radius: 50%;
		border: 1.5px solid var(--border-strong);
		background: var(--bg-elev);
		color: var(--muted);
		font-size: 0.78rem;
		font-weight: 800;
		transition:
			background 0.3s var(--ease),
			color 0.3s var(--ease),
			transform 0.3s var(--ease-spring),
			box-shadow 0.3s var(--ease);
	}

	.outbreaks li.reached {
		background: color-mix(in srgb, var(--bad) 40%, var(--bg-elev));
		border-color: color-mix(in srgb, var(--bad) 75%, var(--border));
		color: var(--fg-strong);
	}

	.outbreaks li.skull {
		border-color: color-mix(in srgb, var(--bad) 80%, var(--border));
		color: var(--bad);
		background: color-mix(in srgb, var(--bad) 12%, var(--bg-elev));
	}

	.outbreaks li.current {
		transform: scale(1.18);
		background: var(--accent);
		border-color: var(--accent-hi);
		color: var(--accent-ink);
		box-shadow: var(--glow-accent);
		z-index: 1;
	}

	.outbreaks li.skull.current {
		background: var(--bad);
		border-color: var(--bad);
		color: #fff;
		box-shadow: 0 0 18px color-mix(in srgb, var(--bad) 70%, transparent);
	}

	/* infection rate: a lit slider rolls to the current step */
	.rate {
		--gap: 4px;
		position: relative;
		display: grid;
		grid-template-columns: repeat(7, 1fr);
		gap: var(--gap);
	}

	.rate li {
		position: relative;
		z-index: 1;
		display: grid;
		place-items: center;
		padding: 0.3rem 0;
		border-radius: 7px;
		border: 1px solid var(--border);
		background: var(--bg-elev);
		font-family: var(--font-display);
		font-size: 1.05rem;
		font-weight: 700;
		color: var(--muted);
		transition: color 0.3s var(--ease);
	}

	.rate li.slider {
		position: absolute;
		z-index: 0;
		top: 0;
		bottom: 0;
		left: 0;
		width: calc((100% - 6 * var(--gap)) / 7);
		padding: 0;
		border-color: var(--accent-hi);
		background: linear-gradient(180deg, var(--accent-hi), var(--accent));
		box-shadow: var(--glow-accent);
		transform: translateX(calc(var(--i) * (100% + var(--gap))));
		transition: transform 0.55s var(--ease-spring);
	}

	.rate li.passed {
		color: color-mix(in srgb, var(--muted) 55%, transparent);
		background: color-mix(in srgb, var(--bg-elev) 70%, transparent);
	}

	.rate li.current {
		color: var(--accent-ink);
		border-color: transparent;
		background: transparent;
	}

	/* The cures, counters and piles take fewer columns when large text would not fit. */

	/* cure tray */
	.cures {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, max(3.6rem, 20%)), 1fr));
		gap: 0.35rem;
	}

	.cures li {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 0.12rem;
		padding: 0.5rem 0.1rem 0.4rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border);
		background: color-mix(in srgb, var(--bg-elev) 85%, transparent);
		text-align: center;
	}

	.cures li.cured {
		border-color: color-mix(in srgb, var(--good) 55%, var(--border));
	}

	.cures li.eradicated {
		border-color: var(--good);
		background: color-mix(in srgb, var(--good) 10%, var(--bg-elev));
	}

	.who {
		display: inline-flex;
		align-items: center;
		gap: 0.2rem;
		font-size: 0.74rem;
		font-weight: 700;
	}

	.st {
		font-size: 0.68rem;
		font-weight: 650;
		color: var(--muted);
		line-height: 1.1;
	}

	.cured .st,
	.eradicated .st {
		color: var(--good);
	}

	/* cube supply: two rows of twelve pips per color */
	.supply {
		display: flex;
		flex-direction: column;
		gap: 0.45rem;
	}

	.supply li {
		display: grid;
		grid-template-columns: auto 1fr 2.6rem;
		align-items: center;
		gap: 0.55rem;
	}

	.pips {
		display: grid;
		grid-template-columns: repeat(12, 1fr);
		gap: 2px;
	}

	.pips i {
		aspect-ratio: 1;
		border-radius: 2px;
		border: 1px dashed color-mix(in srgb, var(--fg) 22%, transparent);
	}

	.pips i.on {
		border: 0;
		background: linear-gradient(145deg, var(--hi), var(--lo));
		box-shadow:
			inset 0 0 0 1px rgba(255, 255, 255, 0.22),
			0 1px 1px rgba(0, 0, 0, 0.4);
	}

	.low .pips i.on {
		box-shadow:
			inset 0 0 0 1px rgba(255, 255, 255, 0.35),
			0 0 0 1px color-mix(in srgb, var(--bad) 70%, transparent);
	}

	.cnt {
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		line-height: 1.1;
	}

	.cnt b {
		font-family: var(--font-display);
		font-size: 1.05rem;
	}

	.low .cnt b {
		color: var(--bad);
	}

	/* deck counters */
	.decks {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, max(7rem, 34%)), 1fr));
		gap: 0.4rem;
	}

	.decks li {
		display: grid;
		grid-template-columns: auto 1fr;
		grid-template-areas:
			'ic v'
			'ic k';
		align-items: center;
		column-gap: 0.55rem;
		padding: 0.4rem 0.55rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border);
		background: color-mix(in srgb, var(--bg-elev) 85%, transparent);
	}

	.decks li :global(svg) {
		grid-area: ic;
		color: var(--accent-text);
	}

	.decks b {
		grid-area: v;
		font-family: var(--font-display);
		font-size: 1.15rem;
		line-height: 1.1;
		color: var(--fg-strong);
	}

	.decks .k {
		grid-area: k;
		font-size: 0.7rem;
		font-weight: 650;
		color: var(--muted);
		line-height: 1.1;
	}

	.piles {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, max(4.8rem, 26%)), 1fr));
		gap: 0.4rem;
	}
</style>
