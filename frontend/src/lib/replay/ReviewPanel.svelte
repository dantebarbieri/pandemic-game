<script lang="ts">
	import { onDestroy } from 'svelte';
	import { accounts } from '#lib/play/accounts.svelte.ts';
	import { REVIEW_API } from '#lib/paths.ts';
	import { DEFAULT_SERVER_URL } from '#lib/play/rest-client.ts';
	import { loadReplay, seatName, type ReplayBundle } from './bundle.ts';
	import { estimate, grades, marks, reviewHistory, trend, type Choice, type Grade, type Review } from './review.ts';

	let { source, historyRef, jump, position = 0 }: {
		position?: number;
		source?: () => ReplayBundle | null;
		historyRef?: string | null;
		jump?: (step: number) => void;
	} = $props();

	let worker: Worker | undefined;
	let disposed = false;
	let bundle = $state.raw<ReplayBundle | null>(null);
	let report = $state.raw<Review | null>(null);
	let busy = $state(false);
	let failed = $state(false);
	let open = $state(false);
	let selected = $state(0);
	const choices = $derived(report?.moves.filter(m => m.seat === selected) ?? []);
	const elo = $derived(estimate(choices));
	let filter = $state<Grade | null>(null);
	let focused = $state(false);
	const shown = $derived(choices.filter(m => !filter || m.grade === filter));
	const previous = $derived(shown.findLast(m => m.step - 1 < position));
	const next = $derived(shown.find(m => m.step - 1 > position));
	const current = $derived(shown.find(m => m.step - 1 === position));

	function visit(move?: Choice) {
		if (!move || !jump) return;
		open = false;
		focused = true;
		jump(move.step - 1);
	}

	onDestroy(() => {
		disposed = true;
		worker?.terminate();
	});

	async function fetchGame(ref: string) {
		const bearer = await accounts.bearer().catch(() => undefined);
		const res = await loadReplay(DEFAULT_SERVER_URL, ref, { bearer, canSignIn: false });
		return res.kind === 'ok' ? res.bundle : null;
	}

	function finish(result: Review | null) {
		worker?.terminate();
		busy = false;
		failed = !result;
		report = result;
	}

	async function start() {
		open = !open;
		if (!open || report || busy) return;
		busy = true;
		failed = false;
		try {
			const b = source ? source() : historyRef && await fetchGame(historyRef);
			if (disposed) return;
			if (!b) return finish(null);
			bundle = b;
			selected = b.header.seats.find(s => s.account_id && s.account_id === accounts.account?.id)?.seat ?? 0;
			worker = new Worker(new URL('./review.worker.ts', import.meta.url), { type: 'module' });
			worker.onmessage = (e: MessageEvent<Review | null>) => finish(e.data);
			worker.onerror = () => finish(null);
			worker.postMessage(reviewHistory(b));
		} catch {
			finish(null);
		}
	}

	// Local saves can finish uploading after review. Verify the attributed seat
	// from the private server copy before adding a point to that account's trend.
	$effect(() => {
		const ref = historyRef, b = bundle, result = report, client = accounts.client, id = accounts.account?.id;
		if (!ref || !b || !result || !client || !id) return;
		let canceled = false;
		void (async () => {
			const own = b.header.seats.some(s => s.account_id) ? b : await fetchGame(ref);
			if (!own || canceled || accounts.account?.id !== id || reviewHistory(own) !== reviewHistory(b)) return;
			const point = trend(ref, own, result, id);
			if (point) await client.api(REVIEW_API + ref, { method: 'PUT', body: JSON.stringify(point) });
		})().catch(() => { /* Optional history service; the local review still works. */ });
		return () => { canceled = true; };
	});
</script>

{#snippet mark(grade: Grade)}
	<strong><b data-grade={grade} aria-hidden="true">{marks[grade]}</b> {grade}</strong>
{/snippet}

{#snippet comparison(m: Choice)}
	<details>
		<summary>Played line: {m.played}</summary>
		<p>Alternative: {m.alternative}</p>
		<p>{m.reason} Net for played line: {Math.round(-m.gap)} Planner points.</p>
	</details>
{/snippet}

<section aria-label="Postgame review">
	<button type="button" class="btn" aria-expanded={open} onclick={start}>{open ? 'Hide review' : 'Review decisions'}</button>
	{#if open}
		{#if busy}
			<p role="status">Comparing legal turns…</p>
		{:else if failed}
			<p role="status">Review needs a complete, accessible replay with current rules.</p>
		{:else if report && bundle}
			{@const b = bundle}
			<div class="panel">
				<strong>Team · {b.header.outcome === 'Won' ? 'Victory' : 'Defeat'} · {report.moves.length} decisions</strong>
				<p>City card luck: <strong>{report.matches} matches vs {report.expected.toFixed(1)} expected</strong> across {report.draws} draws.</p>
				<label>Seat <select bind:value={selected} onchange={() => { filter = null; focused = false; }}>
					{#each b.header.seats as s (s.seat)}
						<option value={s.seat}>{s.seat + 1} · {seatName(b, s.seat)}{s.bot_strategy ? ` (${s.bot_strategy})` : ''}</option>
					{/each}
				</select></label>
				<p>{choices.length} decisions · {#if elo}<strong>≈ {elo.rating} Elo</strong> · rough range {elo.lower}–{elo.upper}{:else}No Elo estimate: too few decisions or outside calibration.{/if}</p>
				<div class="grades" role="group" aria-label="Filter decisions">
					<button type="button" class="btn small" aria-pressed={!filter} onclick={() => filter = null}>All {choices.length}</button>
					{#each grades as grade}
						{@const count = choices.filter(m => m.grade === grade).length}
						<button type="button" class="btn small" disabled={!count} aria-label={`${grade} ${count}`}
							aria-pressed={filter === grade} onclick={() => filter = filter === grade ? null : grade}>
							{@render mark(grade)} {count}
						</button>
					{/each}
				</div>
				<details>
					<summary>How this seat was evaluated</summary>
					<p>Gaps up to 20 Planner points are Close. Leads earn Best, or Great from 60. Brilliant requires a first action that trails by more than 20 but leads by at least 150 after follow-ups. Shortfalls earn Inaccuracy, Mistake from 60 or Blunder from 150.</p>
					<p>A match adds to two or more cards of an uncured color before the holder has enough to cure. Expectation uses the remaining city cards each time. Infection luck is outside this measure.</p>
					<p>Only committed action choices and early stops count. A seat includes any substitute. The first action in the played line is real. Both lines project possible follow-ups before drawing, assuming cooperation. Higher Planner points favor the team. Limited search can miss longer plans.</p>
					<p>Single-game Elo compares average missed points with calibrated bots after at least 12 moves in four turns. The range reflects variation across bot games. The result and draw luck add no points. Official ratings are unchanged.</p>
				</details>
				<div class="choices">
					{#each shown as m (m.step)}
						<article>
							{@render mark(m.grade)} · Turn {m.turn}
							{#if jump}<button type="button" class="btn small" onclick={() => visit(m)}>Before step {m.step}</button>{/if}
							{@render comparison(m)}
						</article>
					{/each}
				</div>
			</div>
		{/if}
	{:else if focused && bundle && jump}
		<section aria-label="Replay insights" class="panel">
			<strong>{seatName(bundle, selected)} · {filter ?? 'Decisions'} ({shown.length})</strong>
			<div class="arrows">
				<button type="button" class="btn small" disabled={!previous} onclick={() => visit(previous)}>Previous insight</button>
				<button type="button" class="btn small" disabled={!next} onclick={() => visit(next)}>Next insight</button>
				<button type="button" class="btn small" onclick={() => focused = false}>Hide insights</button>
			</div>
			<div aria-live="polite">
				{#if current}
					{@render mark(current.grade)} · Step {current.step}
					{#key current.step}{@render comparison(current)}{/key}
				{:else}Choose an insight to return to a reviewed step.{/if}
			</div>
		</section>
	{/if}
</section>

<style>
	section { min-width: 0; width: 100%; overflow-wrap: anywhere; }
	.panel { margin-top: .5rem; padding: 1rem; }
	.choices { max-height: 45vh; overflow: auto; }
	article { border-top: 1px solid var(--border); padding: .75rem 0; }
	article button { margin-left: .5rem; }
	p { margin: .45rem 0; }
	details { margin: .75rem 0; }
	select { max-width: 100%; }
	summary { cursor: pointer; }
	.arrows { display: flex; flex-wrap: wrap; gap: .25rem; margin: .5rem 0; }
	.grades { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 8rem), 1fr)); gap: .25rem; }
	.grades button { font-size: .8rem; padding: .25rem; min-height: 44px; }
	.grades [aria-pressed='true'] { outline: 2px solid currentColor; outline-offset: -3px; }
	b { display: inline-block; border-radius: 50%; width: 1.4rem; line-height: 1.4rem; text-align: center; color: white; background: #455064; }
	b[data-grade='Brilliant'] { background: #00685e; }
	b[data-grade='Great'] { background: #2158a6; }
	b[data-grade='Best'] { background: #247036; }
	b[data-grade='Inaccuracy'] { background: #805500; }
	b[data-grade='Mistake'] { background: #9a4108; }
	b[data-grade='Blunder'] { background: #ad2525; }
</style>
