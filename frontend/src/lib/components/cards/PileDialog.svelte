<script lang="ts">
	import { COLORS, type MapCity, type PlayerCard } from '#lib/play/types.ts';
	import { DISEASES, eventName } from '#lib/game/info.ts';
	import CardChip from '../CardChip.svelte';
	import Modal from '../Modal.svelte';

	interface Props {
		title: string;
		cards: readonly PlayerCard[];
		cities: readonly MapCity[];
		onclose: () => void;
		/** Short explanation under the title. */
		note?: string;
		emptyText?: string;
	}

	let { title, cards, cities, onclose, note, emptyText = 'Nothing here yet.' }: Props = $props();

	type Sort = 'recent' | 'color' | 'name';
	let sort = $state<Sort>('recent');

	const label = (c: PlayerCard) =>
		c.type === 'City' ? (cities[c.value]?.name ?? '') : c.type === 'Event' ? eventName(c.value) : 'Epidemic';

	interface Group {
		heading: string | null;
		cards: PlayerCard[];
	}

	const groups = $derived.by((): Group[] => {
		if (sort === 'recent') return [{ heading: null, cards: [...cards].reverse() }];
		if (sort === 'name') {
			return [{ heading: null, cards: [...cards].sort((a, b) => label(a).localeCompare(label(b))) }];
		}
		const out: Group[] = [];
		for (const color of COLORS) {
			const list = cards.filter((c) => c.type === 'City' && cities[c.value]?.color === color);
			if (list.length) out.push({ heading: DISEASES[color].name, cards: list });
		}
		const other = cards.filter((c) => c.type !== 'City');
		if (other.length) out.push({ heading: 'Events and epidemics', cards: other });
		return out;
	});

	const sorts: { id: Sort; label: string }[] = [
		{ id: 'recent', label: 'Newest first' },
		{ id: 'color', label: 'By color' },
		{ id: 'name', label: 'A to Z' }
	];
</script>

<Modal {title} {onclose} size="lg">
	{#if note}<p class="note">{note}</p>{/if}
	{#if cards.length === 0}
		<p class="empty">{emptyText}</p>
	{:else}
		<div class="bar">
			<span class="count" aria-live="polite">{cards.length} {cards.length === 1 ? 'card' : 'cards'}</span>
			<div class="seg" role="group" aria-label="Sort cards">
				{#each sorts as s (s.id)}
					<button type="button" class:on={sort === s.id} aria-pressed={sort === s.id} onclick={() => (sort = s.id)}>
						{s.label}
					</button>
				{/each}
			</div>
		</div>
		{#each groups as g (g.heading ?? 'all')}
			<section>
				{#if g.heading}<h3>{g.heading} <small>{g.cards.length}</small></h3>{/if}
				<div class="grid">
					{#each g.cards as card, i (`${card.type}-${'value' in card ? card.value : ''}-${i}`)}
						<CardChip {card} {cities} />
					{/each}
				</div>
			</section>
		{/each}
	{/if}
</Modal>

<style>
	.note {
		margin: 0 0 0.7rem;
		color: var(--muted);
		font-size: 0.92rem;
	}

	.empty {
		margin: 1.5rem 0;
		text-align: center;
		color: var(--muted);
	}

	.bar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
		margin-bottom: 0.9rem;
	}

	.count {
		font-weight: 700;
		font-size: 0.9rem;
		color: var(--muted);
	}

	section + section {
		margin-top: 1rem;
	}

	h3 {
		display: flex;
		align-items: baseline;
		gap: 0.5rem;
		margin: 0 0 0.55rem;
		font-family: var(--font);
		font-size: 0.78rem;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--muted);
	}

	h3 small {
		font-size: 0.78rem;
		font-weight: 700;
		color: var(--accent-text);
	}

	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(5.4rem, 1fr));
		gap: 0.7rem 0.6rem;
		padding: 0.2rem;
	}
</style>
