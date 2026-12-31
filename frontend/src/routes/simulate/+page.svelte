<script lang="ts">
	import { resolve } from '$app/paths';
	import { onDestroy } from 'svelte';
	import { randomSeed } from '#lib/play/session.ts';
	import { DIFFICULTIES, type Difficulty } from '#lib/play/types.ts';
	import { lossKey, summarize, watchHref, wilson } from '#lib/replay/sim.ts';
	import type { SimResult, SimSpec } from '#lib/wasm.ts';

	const STRATEGIES = [
		{ id: 'heuristic', label: 'Heuristic' },
		{ id: 'rollout', label: 'Rollout (slow)' },
		{ id: 'planner', label: 'Planner (strongest, slowest)' },
		{ id: 'random', label: 'Random' }
	];

	let players = $state(2);
	let difficulty = $state<Difficulty>('Introductory');
	let strategies = $state<string[]>(Array.from({ length: 6 }, () => 'heuristic'));
	let count = $state(20);
	let results = $state.raw<SimResult[]>([]);
	/** Difficulty and lineup of the last run, so each row can be re-simulated. */
	let ran = $state.raw<{ difficulty: Difficulty; strategies: string[] }>({ difficulty: 'Introductory', strategies: [] });
	let watchSeed = $state('');
	const seedOk = $derived(/^\d{1,20}$/.test(watchSeed.trim()) && BigInt(watchSeed.trim()) <= 0xffff_ffff_ffff_ffffn);
	let running = $state(false);
	let error = $state<string | null>(null);

	let worker: Worker | null = null;
	let runId = 0;

	const summary = $derived(summarize(results));
	const interval = $derived(wilson(summary.wins, summary.games));
	const pct = (x: number) => `${(x * 100).toFixed(1)}%`;

	function getWorker(): Worker {
		worker ??= new Worker(new URL('../../lib/replay/sim.worker.ts', import.meta.url), { type: 'module' });
		return worker;
	}

	function runOne(w: Worker, id: number, spec: SimSpec): Promise<SimResult> {
		return new Promise((resolve, reject) => {
			const onmsg = (e: MessageEvent<{ id: number; result?: SimResult; error?: string }>) => {
				if (e.data.id !== id) return;
				w.removeEventListener('message', onmsg);
				if (e.data.error) reject(new Error(e.data.error));
				else resolve(e.data.result as SimResult);
			};
			w.addEventListener('message', onmsg);
			w.postMessage({ id, spec });
		});
	}

	async function run() {
		const mine = ++runId;
		running = true;
		error = null;
		results = [];
		ran = { difficulty, strategies: strategies.slice(0, players) };
		const w = getWorker();
		try {
			for (let i = 0; i < count && mine === runId; i++) {
				const spec: SimSpec = {
					difficulty,
					strategies: strategies.slice(0, players),
					seed: randomSeed()
				};
				const r = await runOne(w, mine * 100_000 + i, spec);
				if (mine === runId) results = [...results, r];
			}
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			if (mine === runId) running = false;
		}
	}

	function stop() {
		runId++;
		running = false;
		worker?.terminate();
		worker = null;
	}

	onDestroy(() => worker?.terminate());
</script>

<svelte:head>
	<title>Simulate · Pandemic</title>
</svelte:head>

<section class="panel sim">
	<h1>Bot simulator</h1>
	<p class="muted">
		Bots play whole games against the real rules engine, in this browser. Each game uses a fresh random
		seed; the seed is listed so a game can be studied again.
	</p>
	<div class="grid">
		<label class="field">
			Players
			<select bind:value={players} disabled={running}>
				{#each [2, 3, 4, 5, 6] as n (n)}<option value={n}>{n}</option>{/each}
			</select>
		</label>
		<label class="field">
			Difficulty
			<select bind:value={difficulty} disabled={running}>
				{#each DIFFICULTIES as d (d)}<option value={d}>{d}</option>{/each}
			</select>
		</label>
		<label class="field">
			Games
			<input type="number" min="1" max="1000" bind:value={count} disabled={running} />
		</label>
	</div>
	<div class="grid">
		{#each Array.from({ length: players }, (_, i) => i) as i (i)}
			<label class="field">
				Seat {i + 1}
				<select bind:value={strategies[i]} disabled={running}>
					{#each STRATEGIES as s (s.id)}<option value={s.id}>{s.label}</option>{/each}
				</select>
			</label>
		{/each}
	</div>
	<div class="row">
		{#if running}
			<button type="button" class="btn" onclick={stop}>Stop</button>
			<span class="muted small">Played {results.length} of {count}…</span>
		{:else}
			<button type="button" class="btn primary" onclick={run} data-testid="sim-run">Run</button>
		{/if}
	</div>
	<form
		class="row watch"
		onsubmit={(e) => {
			e.preventDefault();
			if (seedOk) {
				window.location.href = watchHref({
					seed: watchSeed.trim(),
					difficulty,
					strategies: strategies.slice(0, players)
				});
			}
		}}
	>
		<label class="field">
			Watch one game by seed
			<input
				type="text"
				inputmode="numeric"
				placeholder="e.g. 1234567890"
				bind:value={watchSeed}
				data-testid="sim-watch-seed"
			/>
		</label>
		<button type="submit" class="btn" disabled={!seedOk} data-testid="sim-watch-go">Watch</button>
	</form>
	<p class="muted small">
		Watching replays the game move by move with each bot's reasoning, using the players, difficulty and
		seats chosen above. The same seed and lineup always play out the same way.
	</p>
	{#if error}<p class="error" role="alert">{error}</p>{/if}

	{#if summary.games > 0}
		<dl class="stats" data-testid="sim-stats">
			<dt>Win rate</dt>
			<dd>
				{pct(summary.winRate)} ({summary.wins} of {summary.games}; 95% interval {pct(interval[0])}–{pct(interval[1])})
			</dd>
			<dt>Average turns</dt>
			<dd>{summary.avgTurns.toFixed(1)}</dd>
			<dt>Average cures</dt>
			<dd>{summary.avgCures.toFixed(2)}</dd>
			<dt>Average outbreaks</dt>
			<dd>{summary.avgOutbreaks.toFixed(2)}</dd>
			{#each Object.entries(summary.losses) as [why, n] (why)}
				<dt>Lost: {why}</dt>
				<dd>{n}</dd>
			{/each}
		</dl>
		<details>
			<summary>Games</summary>
			<div class="games"><table>
				<thead
					><tr><th>Seed</th><th>Result</th><th>Turns</th><th>Cures</th><th>Outbreaks</th><th></th></tr></thead
				>
				<tbody>
					{#each results as r, i (i)}
						<tr>
							<td><code>{r.seed}</code></td>
							<td>{lossKey(r) ?? 'Won'}</td>
							<td>{r.turns}</td>
							<td>{r.cures}</td>
							<td>{r.outbreaks}</td>
							<td>
								<a
									class="btn small ghost"
									href={watchHref({ seed: r.seed, difficulty: ran.difficulty, strategies: ran.strategies })}
									data-testid="sim-watch">Watch</a
								>
							</td>
						</tr>
					{/each}
				</tbody>
			</table></div>
		</details>
	{/if}
	<p class="small"><a href={resolve('/replay')}>Replays</a></p>
</section>

<style>
	.sim {
		max-width: 46rem;
		margin: 1rem auto;
		padding: 1.4rem;
		display: grid;
		gap: 0.9rem;
		border-radius: var(--radius-lg);
	}

	h1,
	p {
		margin: 0;
	}

	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr));
		gap: 0.6rem;
	}

	.row {
		display: flex;
		align-items: center;
		gap: 0.7rem;
	}

	.small {
		font-size: 0.88rem;
	}

	.watch {
		flex-wrap: wrap;
		align-items: flex-end;
	}

	.watch .field {
		flex: 1 1 12rem;
		min-width: 0;
	}

	.watch input {
		width: 100%;
	}

	details {
		min-width: 0;
	}

	.games {
		overflow-x: auto;
	}

	code {
		word-break: break-all;
	}

	.error {
		color: var(--danger);
	}

	.stats {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 0.3rem 1rem;
		margin: 0;
	}

	.stats dt {
		color: var(--muted);
	}

	.stats dd {
		margin: 0;
	}

	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.86rem;
	}

	th,
	td {
		text-align: left;
		padding: 0.2rem 0.4rem;
	}
</style>
