<script lang="ts">
	import { page } from '$app/state';
	import { onMount } from 'svelte';
	import GameScreen from '#lib/components/GameScreen.svelte';
	import Icon from '#lib/components/ui/Icon.svelte';
	import { DEFAULT_SERVER_URL } from '#lib/play/rest-client.ts';
	import type { MapCity } from '#lib/play/types.ts';
	import {
		actionSummary,
		batchesUpTo,
		downloadBundle,
		epidemicSteps,
		outcomeText,
		parseBundle,
		seatBot,
		seatName,
		takeStashedReplay,
		turnStarts,
		type ReplayBundle
	} from '#lib/replay/bundle.ts';
	import { specFromParams } from '#lib/replay/sim.ts';
	import { loadMap, loadWasm, type SimSpec } from '#lib/wasm.ts';

	let cities = $state.raw<MapCity[]>([]);
	let bundle = $state.raw<ReplayBundle | null>(null);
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
	const turns = $derived(bundle ? turnStarts(bundle) : []);
	const epidemics = $derived(bundle ? epidemicSteps(bundle) : []);
	const batches = $derived(bundle ? batchesUpTo(bundle, step) : []);
	const cityName = (id: number) => cities[id]?.name ?? `city ${id}`;

	onMount(() => {
		loadWasm()
			.then((w) => (cities = loadMap(w)))
			.catch((e: unknown) => (error = `Could not load the map: ${e instanceof Error ? e.message : String(e)}`));
		const ref = page.url.searchParams.get('ref');
		if (page.url.searchParams.get('from') === 'local') {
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
		step = 0;
		error = null;
	}

	/** Plays the bot game again in a worker; bots are seeded from the game seed, so it is the same game. */
	function resimulate(spec: SimSpec) {
		loading = true;
		simWorker = new Worker(new URL('../../lib/replay/sim.worker.ts', import.meta.url), { type: 'module' });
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
		try {
			const res = await fetch(`${DEFAULT_SERVER_URL}/api/replays/${encodeURIComponent(ref)}`);
			if (res.status === 404) {
				throw new Error('No replay with that reference. Replays are kept only on servers with storage.');
			}
			if (!res.ok) throw new Error(`The server answered ${res.status}.`);
			show(parseBundle(await res.text()));
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			loading = false;
		}
	}

	async function importFile(e: Event) {
		const file = (e.currentTarget as HTMLInputElement).files?.[0];
		if (!file) return;
		try {
			show(parseBundle(await file.text()));
		} catch (err) {
			error = err instanceof Error ? err.message : String(err);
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
	<title>Replay · Pandemic</title>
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
		<label class="field">
			Replay file (.json)
			<input type="file" accept="application/json,.json" onchange={importFile} data-testid="replay-file" />
		</label>
		<p class="small"><a href="/simulate">Simulate bot games</a></p>
	</section>
{:else if current}
	{@const b = bundle}
	<section class="panel controls" aria-label="Replay controls">
		<div class="top">
			<strong data-testid="replay-outcome">{outcomeText(b.header.outcome)}</strong>
			<span class="muted small">
				{b.header.config.difficulty} · {b.header.seats.length} players · engine {b.engine_build}
				{#if !b.revealed}· deck order hidden until the game ends{/if}
			</span>
			{#if simulated}
				<span class="muted small" data-testid="replay-sim-seed">
					Simulated · seed <code class="seed">{simulated.seed}</code> · <a href="/simulate">Simulator</a>
				</span>
			{/if}
			<span class="grow"></span>
			<button type="button" class="btn small ghost" onclick={() => downloadBundle(b)}>Export</button>
			<button type="button" class="btn small ghost" onclick={close}>Close</button>
		</div>
		<div class="bar">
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
		<div class="step">
			<p>
				<strong>{seatName(b, current.actor_seat)}</strong>
				{#if seatBot(b, current.actor_seat)}<span class="chip">bot · {seatBot(b, current.actor_seat)}</span>{/if}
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

	.small {
		font-size: 0.88rem;
	}

	.controls {
		display: grid;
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
	}

	.btn.on {
		border-color: var(--accent);
	}

	.step {
		display: grid;
		gap: 0.3rem;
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
