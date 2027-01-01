<script lang="ts">
	import { onDestroy } from 'svelte';
	import { accounts } from '#lib/play/accounts.svelte.ts';
	import { REVIEW_API } from '#lib/paths.ts';
	import { DEFAULT_SERVER_URL } from '#lib/play/rest-client.ts';
	import { loadReplay, seatName, type ReplayBundle } from './bundle.ts';
	import { estimate, reviewHistory, trend, type Review } from './review.ts';

	let { source, historyRef, jump }: {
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
				<p>City card luck: <strong>{report.matches} matches vs {report.expected.toFixed(1)} expected</strong> across {report.draws} draws.
					A match adds to two or more cards of an uncured color before the holder has enough to cure. Expectation uses the remaining city cards each time. Infection luck is outside this measure.</p>
				<label>Seat <select bind:value={selected}>
					{#each b.header.seats as s (s.seat)}
						<option value={s.seat}>{s.seat + 1} · {seatName(b, s.seat)}{s.bot_strategy ? ` (${s.bot_strategy})` : ''}</option>
					{/each}
				</select></label>
				<p>{choices.length} decisions · {#if elo}<strong>≈ {elo.rating} Elo</strong> · rough range {elo.lower}–{elo.upper}{:else}No Elo estimate: too few decisions or outside calibration.{/if}</p>
				<details>
					<summary>How this seat was evaluated</summary>
					<p>Only committed action choices and early stops count. A seat includes any substitute. The first action in the played line is real. Both lines project possible follow-ups before drawing, assuming cooperation. Higher Planner points favor the team. Limited search can miss longer plans.</p>
					<p>Single-game Elo compares average missed points with calibrated bots after at least 12 moves in four turns. The range reflects variation across bot games. The result and draw luck add no points. Official ratings are unchanged.</p>
				</details>
				<div class="choices">
					{#each choices as m (m.step)}
						<article>
							<strong>Turn {m.turn} · {m.gap > 20 ? 'Missed chance' : m.gap < -20 ? 'Strong choice' : 'Close call'}</strong>
							{#if jump}<button type="button" class="btn small" onclick={() => jump?.(m.step - 1)}>Before step {m.step}</button>{/if}
							<p>Played line: {m.played}</p>
							<p>Alternative: {m.alternative}</p>
							<p>{m.reason} Net for played line: {Math.round(-m.gap)} points.</p>
						</article>
					{/each}
				</div>
			</div>
		{/if}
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
</style>
