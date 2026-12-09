<script lang="ts">
	import { describeEvent, summarizeBatch, type LogBatch, type LogContext, type LogTone } from '#lib/game/log.ts';
	import { seatName } from '#lib/play/seating.ts';
	import type { MapCity } from '#lib/play/types.ts';

	interface Props {
		batches: readonly LogBatch[];
		cities: readonly MapCity[];
		names: readonly string[];
	}

	let { batches, cities, names }: Props = $props();

	const ctx: LogContext = $derived({
		city: (id) => cities[id]?.name ?? `city ${id}`,
		seat: (s) => seatName(names, s)
	});

	const newestFirst = $derived([...batches].reverse());
	const mark: Record<LogTone, string> = { info: '•', turn: '▶', good: '✓', bad: '✗', warn: '▲' };
	const toneWord: Record<LogTone, string> = {
		info: '',
		turn: 'Turn: ',
		good: 'Good: ',
		bad: 'Bad: ',
		warn: 'Warning: '
	};
</script>

<section class="panel log" aria-label="Event log">
	<h2>Log</h2>
	{#if newestFirst.length === 0}
		<p class="muted">Nothing has happened yet.</p>
	{/if}
	<div class="list" role="log" aria-live="polite">
		{#each newestFirst as batch, idx (batch.id)}
			{@const sum = summarizeBatch(batch.events)}
			<div class="batch" class:latest={idx === 0} class:alert={sum.headline === 'bad'}>
				<div class="who">
					{batch.actor === null ? 'Table' : seatName(names, batch.actor)}
					{#if sum.epidemics > 0}<span class="chip bad">Epidemic</span>{/if}
					{#if sum.outbreaks > 0}
						<span class="chip bad">{sum.outbreaks} outbreak{sum.outbreaks === 1 ? '' : 's'}</span>
					{/if}
				</div>
				<ul>
					{#each batch.events as ev, i (i)}
						{@const line = describeEvent(ev, ctx)}
						<li class={line.tone}>
							<span class="mark" aria-hidden="true">{mark[line.tone]}</span>
							<span class="sr-only">{toneWord[line.tone]}</span>
							<span>{line.text}</span>
						</li>
					{/each}
				</ul>
			</div>
		{/each}
	</div>
</section>

<style>
	.list {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		max-height: 22rem;
		overflow: auto;
	}

	.batch {
		border-left: 3px solid var(--border);
		padding: 0.15rem 0 0.15rem 0.6rem;
	}

	.batch.latest {
		border-left-color: var(--accent);
		background: color-mix(in srgb, var(--accent) 8%, transparent);
	}

	.batch.alert {
		border-left-color: var(--bad);
	}

	.who {
		font-size: 0.8rem;
		font-weight: 700;
		color: var(--muted);
		display: flex;
		gap: 0.35rem;
		align-items: center;
		flex-wrap: wrap;
	}

	.chip.bad {
		border-color: var(--bad);
		color: var(--bad);
		font-weight: 700;
	}

	ul {
		list-style: none;
		margin: 0.15rem 0 0;
		padding: 0;
	}

	li {
		display: flex;
		gap: 0.4rem;
		font-size: 0.88rem;
		padding: 0.05rem 0;
	}

	.mark {
		width: 1rem;
		flex: none;
		text-align: center;
	}

	li.good {
		color: var(--good);
	}

	li.bad {
		color: var(--bad);
	}

	li.warn {
		color: var(--warn);
	}

	li.turn {
		font-weight: 700;
	}
</style>
