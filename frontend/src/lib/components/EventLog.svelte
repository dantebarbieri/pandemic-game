<script lang="ts">
	import type { IconName } from '#lib/art/icons.ts';
	import { describeEvent, summarizeBatch, type LogBatch, type LogContext, type LogTone } from '#lib/game/log.ts';
	import { seatName } from '#lib/play/seating.ts';
	import type { MapCity } from '#lib/play/types.ts';
	import Icon from './ui/Icon.svelte';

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
	const mark: Record<LogTone, IconName | null> = {
		info: null,
		turn: 'move',
		good: 'check',
		bad: 'x',
		warn: 'warn'
	};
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
		<p class="empty muted">Nothing has happened yet. The first move will show up here.</p>
	{/if}
	<div class="list" role="log" aria-live="polite">
		{#each newestFirst as batch, idx (batch.id)}
			{@const sum = summarizeBatch(batch.events)}
			<div class="batch" class:latest={idx === 0} class:alert={sum.headline === 'bad'}>
				<div class="who">
					<span class="nm">{batch.actor === null ? 'Table' : seatName(names, batch.actor)}</span>
					{#if sum.epidemics > 0}<span class="chip bad">Epidemic</span>{/if}
					{#if sum.outbreaks > 0}
						<span class="chip bad">{sum.outbreaks} outbreak{sum.outbreaks === 1 ? '' : 's'}</span>
					{/if}
				</div>
				<ul>
					{#each batch.events as ev, i (i)}
						{@const line = describeEvent(ev, ctx)}
						<li class={line.tone}>
							<span class="mark" aria-hidden="true">
								{#if mark[line.tone]}
									<Icon name={mark[line.tone]!} size={13} />
								{:else}
									<i class="dot"></i>
								{/if}
							</span>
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
	.empty {
		margin: 0;
		font-size: 0.9rem;
	}

	.list {
		display: flex;
		flex-direction: column;
		gap: 0.45rem;
		max-height: min(26rem, 60vh);
		overflow: auto;
		margin-right: -0.3rem;
		padding-right: 0.3rem;
	}

	.batch {
		border-left: 3px solid var(--border);
		border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
		padding: 0.3rem 0.4rem 0.3rem 0.65rem;
	}

	.batch.latest {
		border-left-color: var(--accent);
		background: linear-gradient(90deg, color-mix(in srgb, var(--accent) 12%, transparent), transparent);
	}

	.batch.alert {
		border-left-color: var(--bad);
		background: linear-gradient(90deg, color-mix(in srgb, var(--bad) 12%, transparent), transparent);
	}

	.who {
		font-size: 0.72rem;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.08em;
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
		letter-spacing: 0;
		text-transform: none;
	}

	ul {
		list-style: none;
		margin: 0.2rem 0 0;
		padding: 0;
	}

	li {
		display: flex;
		gap: 0.45rem;
		font-size: 0.88rem;
		line-height: 1.4;
		padding: 0.08rem 0;
	}

	.mark {
		width: 1rem;
		height: 1.23rem;
		flex: none;
		display: inline-grid;
		place-items: center;
	}

	.dot {
		width: 0.3rem;
		height: 0.3rem;
		border-radius: 50%;
		background: currentColor;
		opacity: 0.55;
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
		color: var(--fg-strong);
	}
</style>
