<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { onMount, type Snippet } from 'svelte';
	import AccountHeader from '#lib/components/AccountHeader.svelte';
	import GameScreen from '#lib/components/GameScreen.svelte';
	import ReviewPanel from './ReviewPanel.svelte';
	import ShareReplay from '#lib/components/ShareReplay.svelte';
	import BotBadge from '#lib/components/ui/BotBadge.svelte';
	import Icon from '#lib/components/ui/Icon.svelte';
	import { accounts } from '#lib/play/accounts.svelte.ts';
	import { DEFAULT_SERVER_URL } from '#lib/play/rest-client.ts';
	import type { MapCity } from '#lib/play/types.ts';
	import {
		actionSummary,
		batchesUpTo,
		downloadBundle,
		epidemicSteps,
		loadReplay,
		outcomeText,
		parseBundle,
		seatBots,
		seatName,
		takeStashedReplay,
		turnStarts,
		UnsupportedReplayError,
		type ReplayBundle
	} from '#lib/replay/bundle.ts';
	import { specFromParams } from '#lib/replay/sim.ts';
	import { loadMap, loadWasm, type SimSpec } from '#lib/wasm.ts';

	interface Props {
		/** A server replay reference from the `/replay/{id}` deep link. */
		id?: string | null;
		/** A bundle to show at once, on a page of its own with its own title and `intro`. */
		given?: ReplayBundle | null;
		intro?: Snippet;
	}

	let { id = null, given = null, intro }: Props = $props();

	let cities = $state.raw<MapCity[]>([]);
	/** The ref waiting for the person to sign in. */
	let signinRef = $state<string | null>(null);
	let unavailable = $state(false);
	/** A replay this build cannot show: its JSON, offered for download. */
	let unsupported = $state.raw<{ raw: string; message: string } | null>(null);
	let bundle = $state.raw<ReplayBundle | null>(null);
	/** The server's reference to the bundle on screen, if it came from there. */
	let shownRef = $state<string | null>(null);
	/** Whether the game is over even if nobody won or lost: the server only keeps replays of those. */
	const ended = $derived(!!given || !!shownRef);
	let step = $state(0);
	let error = $state<string | null>(null);
	let loading = $state(false);
	let playing = $state(false);
	let timer: ReturnType<typeof setInterval> | null = null;
	/** Set when the bundle was re-simulated from a seed and lineup. */
	let simulated = $state.raw<SimSpec | null>(null);
	let simWorker: Worker | null = null;

	const last = $derived(bundle ? bundle.steps.length - 1 : 0);
	const current = $derived(bundle ? bundle.steps[step] : null);
	const names = $derived(bundle ? bundle.header.seats.map((s) => s.display_name) : []);
	const bots = $derived(bundle ? seatBots(bundle, step) : []);
	const turns = $derived(bundle ? turnStarts(bundle) : []);
	const epidemics = $derived(bundle ? epidemicSteps(bundle) : []);
	const batches = $derived(bundle ? batchesUpTo(bundle, step) : []);
	const cityName = (id: number) => cities[id]?.name ?? `city ${id}`;

	onMount(() => {
		loadWasm()
			.then((w) => (cities = loadMap(w)))
			.catch((e: unknown) => (error = `Could not load the map: ${e instanceof Error ? e.message : String(e)}`));
		const ref = id ?? page.url.searchParams.get('ref');
		if (given) {
			show(given);
		} else if (page.url.searchParams.get('from') === 'local') {
			const b = takeStashedReplay();
			if (b) show(b);
			else error = 'The local game is no longer in memory. Open its replay again from the game.';
		} else if (ref) {
			void fetchRef(ref);
		} else {
			try {
				const spec = specFromParams(page.url.searchParams);
				if (spec) resimulate(spec);
			} catch (e) {
				error = e instanceof Error ? e.message : String(e);
			}
		}
		return () => {
			stop();
			simWorker?.terminate();
		};
	});

	function show(b: ReplayBundle) {
		stop();
		bundle = b;
		shownRef = null;
		step = 0;
		error = null;
		unsupported = null;
		unavailable = false;
		signinRef = null;
	}

	/** Plays the bot game again in a worker; bots are seeded from the game seed, so it is the same game. */
	function resimulate(spec: SimSpec) {
		loading = true;
		simWorker = new Worker(new URL('./sim.worker.ts', import.meta.url), { type: 'module' });
		simWorker.onmessage = (e: MessageEvent<{ result?: unknown; error?: string }>) => {
			loading = false;
			simWorker?.terminate();
			simWorker = null;
			try {
				if (e.data.error) throw new Error(e.data.error);
				show(parseBundle(JSON.stringify(e.data.result)));
				simulated = spec;
			} catch (err) {
				error = err instanceof Error ? err.message : String(err);
			}
		};
		simWorker.postMessage({ id: 0, spec, replay: true });
	}

	async function fetchRef(ref: string) {
		loading = true;
		error = null;
		unavailable = false;
		try {
			await accounts.init();
			// Many replays are open to anyone, so an account that cannot be confirmed is no reason to stop.
			const bearer = await accounts.bearer().catch(() => undefined);
			const res = await loadReplay(DEFAULT_SERVER_URL, ref, {
				bearer,
				canSignIn: accounts.client !== null && !accounts.account
			});
			signinRef = res.kind === 'signin' ? ref : null;
			if (res.kind === 'ok') {
				show(res.bundle);
				shownRef = ref;
			} else if (res.kind === 'unsupported') unsupported = { raw: res.raw, message: res.message };
			else if (res.kind === 'unavailable') unavailable = true;
			else if (res.kind === 'error') error = res.message;
		} finally {
			loading = false;
		}
	}

	// Retry once the person signs in from the prompt.
	$effect(() => {
		if (signinRef && accounts.account && !loading) void fetchRef(signinRef);
	});

	async function importFile(e: Event) {
		const file = (e.currentTarget as HTMLInputElement).files?.[0];
		if (!file) return;
		try {
			show(parseBundle(await file.text()));
		} catch (err) {
			if (err instanceof UnsupportedReplayError) unsupported = { raw: err.raw, message: err.message };
			else error = err instanceof Error ? err.message : String(err);
		}
	}

	function go(to: number) {
		step = Math.min(Math.max(to, 0), last);
	}

	function stop() {
		playing = false;
		if (timer !== null) clearInterval(timer);
		timer = null;
	}

	function togglePlay() {
		if (playing) {
			stop();
			return;
		}
		if (step >= last) step = 0;
		playing = true;
		timer = setInterval(() => {
			if (step >= last) stop();
			else step++;
		}, 700);
	}

	function close() {
		stop();
		bundle = null;
		simulated = null;
	}

	function onkey(e: KeyboardEvent) {
		if (!bundle || (e.target as HTMLElement | null)?.closest('input, select, textarea')) return;
		if (e.key === 'ArrowRight') go(step + 1);
		else if (e.key === 'ArrowLeft') go(step - 1);
		else if (e.key === 'Home') go(0);
		else if (e.key === 'End') go(last);
		else return;
		e.preventDefault();
	}

	function cardName(c: ReplayBundle['steps'][number]['view_after']['player_deck'][number]): string {
		if (c.type === 'City') return cityName(c.value);
		return c.type === 'Event' ? c.value : 'EPIDEMIC';
	}
</script>

<svelte:head>
	{#if !given}<title>Replay · Pandemic</title>{/if}
</svelte:head>
<svelte:window onkeydown={onkey} />

{#if !bundle}
	<section class="panel intro">
		<h1>Replays</h1>
		<p class="muted">
			Step through a game move by move, with the decks revealed once it is over and the reasoning of
			any bot that played. Open one from the end of a game, or load a replay file.
		</p>
		{#if loading}<p class="muted" data-testid="replay-loading">
				<Icon name="hourglass" size={16} /> Loading the replay…
			</p>{/if}
		{#if error}<p class="error" role="alert">{error}</p>{/if}
		{#if signinRef}
			<div class="signin" data-testid="replay-signin">
				<p>Sign in to view this replay</p>
				<AccountHeader />
			</div>
		{/if}
		{#if unavailable}<p class="error" role="alert" data-testid="replay-unavailable">Replay unavailable</p>{/if}
		{#if unsupported}
			<div data-testid="replay-unsupported">
				<p class="error" role="alert">{unsupported.message}</p>
				<button type="button" class="btn small" onclick={() => unsupported && downloadBundle(unsupported.raw)}>
					Download replay JSON
				</button>
			</div>
		{/if}
		<label class="field">
			Replay file (.json)
			<input type="file" accept="application/json,.json" onchange={importFile} data-testid="replay-file" />
		</label>
		<p class="small"><a href={resolve('/simulate')}>Simulate bot games</a></p>
	</section>
{:else if current}
	{@const b = bundle}
	{@render intro?.()}
	<section class="panel controls" aria-label="Replay controls">
		<div class="top">
			<strong data-testid="replay-outcome">{ended && !b.header.outcome ? 'Ended early' : outcomeText(b.header.outcome)}</strong>
			<span class="muted small">
				{b.header.config.difficulty} · {b.header.seats.length} players · engine {b.engine_build}
				{#if !b.revealed}· {ended ? 'draw piles hidden' : 'deck order hidden until the game ends'}{/if}
			</span>
			{#if simulated}
				<span class="muted small" data-testid="replay-sim-seed">
					Simulated · seed <code class="seed">{simulated.seed}</code> · <a href={resolve('/simulate')}>Simulator</a>
				</span>
			{/if}
			<span class="grow"></span>
			{#if shownRef}<ShareReplay localRef={shownRef} small />{/if}
			<button type="button" class="btn small ghost" onclick={() => downloadBundle(b)}>Export</button>
			{#if !given}<button type="button" class="btn small ghost" onclick={close}>Close</button>{/if}
		</div>
		<div class="bar transport">
			<button type="button" class="btn small" aria-label="First step" onclick={() => go(0)}>⏮</button>
			<button type="button" class="btn small" aria-label="Previous step" onclick={() => go(step - 1)}>◀</button>
			<button type="button" class="btn small primary" onclick={togglePlay} data-testid="replay-play">
				{playing ? 'Pause' : 'Play'}
			</button>
			<button type="button" class="btn small" aria-label="Next step" onclick={() => go(step + 1)} data-testid="replay-next"
				>▶</button
			>
			<button type="button" class="btn small" aria-label="Last step" onclick={() => go(last)}>⏭</button>
			<input
				type="range"
				min="0"
				max={last}
				value={step}
				oninput={(e) => go(Number(e.currentTarget.value))}
				aria-label="Step"
			/>
			<span class="small" data-testid="replay-step">Step {step} of {last}</span>
		</div>
		<div class="bar">
			<label class="small">
				Turn
				<select
					value={turns.findLast((t) => t.step <= step)?.step ?? 0}
					onchange={(e) => go(Number(e.currentTarget.value))}
				>
					{#each turns as t (t.step)}
						<option value={t.step}>Turn {t.turn} · {seatName(b, t.seat)}</option>
					{/each}
				</select>
			</label>
			{#if epidemics.length}
				<span class="small">Epidemics:</span>
				{#each epidemics as e, i (e)}
					<button type="button" class="btn small ghost" class:on={e === step} onclick={() => go(e)}>{i + 1}</button>
				{/each}
			{/if}
		</div>
		{#if b.header.outcome && b.revealed}
			{#key b}
				<ReviewPanel source={() => b} historyRef={given ? null : shownRef} position={step} jump={to => { stop(); go(to); }} />
			{/key}
		{/if}
		<div class="step">
			<p>
				<strong>{seatName(b, current.actor_seat)}</strong>
				{#key current.actor_seat}
					{#if current.actor_seat !== undefined && bots[current.actor_seat]}
						<BotBadge name={seatName(b, current.actor_seat)} bot={bots[current.actor_seat]!} />
					{/if}
				{/key}
				— {current.label}
			</p>
			{#if current.annotation}
				<details open>
					<summary>Why the bot chose this ({current.annotation.note})</summary>
					<ol class="cands">
						{#each current.annotation.candidates as c, i (i)}
							<li><span>{actionSummary(c.action, cityName)}</span><code>{c.score.toFixed(2)}</code></li>
						{/each}
					</ol>
				</details>
			{/if}
			{#if b.revealed}
				<details>
					<summary>Decks (top first)</summary>
					<p class="small"><strong>Player:</strong> {current.view_after.player_deck.map(cardName).join(', ')}</p>
					<p class="small"><strong>Infection:</strong> {current.view_after.infection_deck.map(cityName).join(', ')}</p>
				</details>
			{/if}
		</div>
	</section>
	{#if cities.length}
		<GameScreen
			view={current.view_after}
			{cities}
			{names}
			{bots}
			{batches}
			lastEvents={current.events}
			onaction={() => {}}
		/>
	{:else if error}
		<p class="error" role="alert">{error}</p>
	{/if}
{/if}

<style>
	.intro {
		max-width: 34rem;
		margin: 1rem auto;
		padding: 1.4rem;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.8rem;
		border-radius: var(--radius-lg);
	}

	.intro input[type='file'] {
		max-width: 100%;
	}

	h1,
	p {
		margin: 0;
	}

	.error {
		color: var(--danger);
	}

	.signin {
		display: grid;
		gap: 0.4rem;
	}

	.small {
		font-size: 0.88rem;
	}

	.controls {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.5rem;
		padding: 0.8rem 1rem;
		margin-bottom: 0.6rem;
		border-radius: var(--radius);
	}

	.top,
	.bar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem 0.6rem;
	}

	.grow {
		flex: 1;
	}

	.seed {
		word-break: break-all;
	}

	.bar input[type='range'] {
		flex: 1 1 10rem;
		min-width: 0;
	}

	/* On a phone the slider takes its own row, so the step buttons stay together on one. */
	@media (max-width: 479px) {
		.bar input[type='range'] {
			flex-basis: 100%;
		}

		.transport .btn {
			flex: 1 1 0;
			min-width: 0;
			padding-inline: 0.3rem;
		}
	}

	.bar label,
	.bar select {
		max-width: 100%;
	}

	.btn.on {
		border-color: var(--accent);
	}

	.step {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.3rem;
	}

	/* Room for the bot badge's touch target between the controls above and below. */
	@media (any-pointer: coarse) {
		.step p {
			margin-block: 0.45rem;
		}
	}

	.cands {
		margin: 0.3rem 0 0;
		padding-left: 1.4rem;
		font-size: 0.88rem;
	}

	.cands li {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		max-width: 30rem;
	}
</style>
