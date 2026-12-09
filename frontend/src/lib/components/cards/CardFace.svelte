<script lang="ts">
	import { DISEASES, EVENT_INFO, formatPopulation, markerPath } from '#lib/game/info.ts';
	import { skylinePath, motifUrl, SKY_H, SKY_W } from '#lib/art/skyline.ts';
	import type { MapCity, PlayerCard } from '#lib/play/types.ts';
	import EventArt from './EventArt.svelte';

	interface Props {
		card: PlayerCard;
		cities: readonly MapCity[];
	}

	let { card, cities }: Props = $props();

	const city = $derived(card.type === 'City' ? (cities[card.value] ?? null) : null);
	const info = $derived(city ? DISEASES[city.color] : null);
	const name = $derived(
		city ? city.name : card.type === 'Event' ? EVENT_INFO[card.value].name : 'Epidemic'
	);
	const sizeClass = $derived(name.length > 14 ? 'xl' : name.length > 10 ? 'l' : name.length > 7 ? 'm' : 's');
	const far = $derived(city && info ? skylinePath(city.id + 91, info.shape) : '');
	const near = $derived(city && info ? skylinePath(city.id, info.shape) : '');
	const motif = $derived(info ? motifUrl((x, y, r) => markerPath(info.shape, x, y, r)) : 'none');
	const spikes = Array.from({ length: 12 }, (_, i) => i * 30);
</script>

<div class="cq">
	<div
		class="face {card.type.toLowerCase()}"
		style={info ? `--hi:${info.hi};--lo:${info.lo};--motif:${motif}` : undefined}
	>
		<div class="band">
			{#if city && info}
				<svg class="sky" viewBox="0 0 {SKY_W} {SKY_H}" preserveAspectRatio="none" aria-hidden="true">
					<path class="far" d={far} />
					<path class="near" d={near} />
				</svg>
				<svg class="badge" viewBox="-12 -12 24 24" aria-hidden="true">
					<path d={markerPath(info.shape, 0, 0, 10)} />
					<text y="3.6" text-anchor="middle">{info.letter}</text>
				</svg>
			{:else if card.type === 'Event'}
				<EventArt kind={card.value} />
				<span class="star" aria-hidden="true">
					<svg viewBox="-12 -12 24 24">
						<path d="m0-9 2.4 5 5.4.8-3.9 3.8.9 5.4L0 3.4l-4.8 2.6.9-5.4-3.9-3.8 5.4-.8z" />
					</svg>
				</span>
			{:else}
				<svg class="virus" viewBox="-32 -22 64 44" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
					<circle class="halo" r="20" />
					<circle class="halo" r="29" />
					{#each spikes as a (a)}
						<g transform="rotate({a})">
							<path class="spike" d="M0-11V-19" />
							<circle class="knob" cy="-21" r="2.4" />
						</g>
					{/each}
					<circle class="core" r="11" />
					<circle class="spot" cx="-4" cy="-3" r="2" />
					<circle class="spot" cx="4" cy="3" r="1.5" />
					<circle class="spot" cx="3" cy="-5.5" r="1.1" />
				</svg>
			{/if}
		</div>
		<div class="body">
			<span class="label">
				{card.type === 'City' ? 'City' : card.type === 'Event' ? 'Event' : 'Danger'}
			</span>
			<span class="name {sizeClass}">{name}</span>
			{#if city}
				<span class="sub">{city.country}</span>
				<span class="meta">
					<span>Pop. {formatPopulation(city.population)}</span>
					<span>{info?.region}</span>
				</span>
			{:else if card.type === 'Event'}
				<span class="sub effect">{EVENT_INFO[card.value].short}</span>
			{:else}
				<span class="sub effect">
					Rate rises, a city is hit hard, then the old infections return to the top.
				</span>
			{/if}
		</div>
	</div>
</div>

<style>
	.cq {
		container-type: inline-size;
		width: 100%;
	}

	.face {
		--hi: #6aaeff;
		--lo: #2358c4;
		display: flex;
		flex-direction: column;
		width: 100%;
		aspect-ratio: 5 / 7;
		border-radius: 8cqw;
		overflow: hidden;
		background:
			linear-gradient(180deg, rgba(255, 255, 255, 0.55), transparent 40%),
			linear-gradient(180deg, var(--card-face), var(--card-face-2));
		border: 1px solid var(--card-line);
		box-shadow:
			inset 0 0 0 1.4cqw var(--card-face),
			inset 0 0 0 1.9cqw color-mix(in srgb, var(--lo) 55%, var(--card-line));
		color: var(--card-ink);
		text-align: left;
		position: relative;
	}

	.band {
		position: relative;
		flex: 0 0 50%;
		margin: 3cqw 3cqw 0;
		border-radius: 5.5cqw 5.5cqw 1.5cqw 1.5cqw;
		overflow: hidden;
		background:
			radial-gradient(120% 90% at 30% 0%, color-mix(in srgb, white 28%, var(--hi)), transparent 70%),
			linear-gradient(180deg, var(--hi), var(--lo));
		box-shadow: inset 0 -1px 0 rgba(0, 0, 0, 0.25);
	}

	.city .band::before {
		content: '';
		position: absolute;
		inset: 0;
		background-image: var(--motif);
		background-size: 14cqw;
		opacity: 0.17;
	}

	.sky {
		position: absolute;
		left: 0;
		right: 0;
		bottom: 0;
		width: 100%;
		height: 62%;
	}

	.sky .far {
		fill: rgba(255, 255, 255, 0.2);
		transform: translate(2.5px, -3px);
	}

	.sky .near {
		fill: rgba(8, 14, 26, 0.55);
	}

	.badge {
		position: absolute;
		left: 4cqw;
		top: 4cqw;
		width: 24cqw;
		height: 24cqw;
		filter: drop-shadow(0 1px 1.5px rgba(0, 0, 0, 0.45));
	}

	.badge path {
		fill: var(--card-face);
		stroke: var(--card-ink);
		stroke-width: 1.5;
	}

	.badge text {
		font-family: var(--font);
		font-weight: 850;
		font-size: 10px;
		fill: var(--card-ink);
	}

	.event .band {
		--hi: #4b6fd6;
		--lo: #14224f;
	}

	.event {
		--lo: #14224f;
	}

	.event .band::after {
		content: '';
		position: absolute;
		inset: 0;
		background: radial-gradient(60% 60% at 50% 45%, rgba(255, 220, 140, 0.22), transparent 70%);
	}

	.star {
		position: absolute;
		left: 4cqw;
		top: 4cqw;
		width: 19cqw;
		height: 19cqw;
		display: grid;
		place-items: center;
		border-radius: 50%;
		background: var(--card-face);
		box-shadow: 0 1px 2px rgba(0, 0, 0, 0.4);
	}

	.star svg {
		width: 78%;
		height: 78%;
		fill: #c58a0d;
	}

	.epidemic {
		--lo: #5a0b12;
		background:
			linear-gradient(180deg, rgba(255, 255, 255, 0.06), transparent 40%),
			linear-gradient(180deg, #2a0b0f, #12070a);
		border-color: #7b1a22;
		color: #f4e3df;
		box-shadow:
			inset 0 0 0 1.4cqw #1a0a0d,
			inset 0 0 0 1.9cqw #8f232c;
	}

	.epidemic .band {
		background:
			radial-gradient(70% 90% at 50% 55%, #b3202c, #5a0b12 70%, #2a0508);
	}

	.epidemic .band::after {
		content: '';
		position: absolute;
		inset: auto 0 0 0;
		height: 14%;
		background: repeating-linear-gradient(-45deg, #f2c230 0 5px, #1a0a0d 5px 10px);
		opacity: 0.85;
	}

	.virus {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
	}

	.virus .halo {
		fill: none;
		stroke: rgba(255, 150, 140, 0.25);
		stroke-width: 0.6;
	}

	.virus .spike {
		stroke: #ffd1c9;
		stroke-width: 1.6;
		stroke-linecap: round;
	}

	.virus .knob {
		fill: #ffb4a8;
	}

	.virus .core {
		fill: #e0453b;
		stroke: #ffd1c9;
		stroke-width: 1.4;
	}

	.virus .spot {
		fill: rgba(70, 5, 10, 0.55);
	}

	.body {
		flex: 1;
		min-height: 0;
		display: flex;
		flex-direction: column;
		justify-content: center;
		gap: 0.6cqw;
		padding: 2cqw 6.5cqw 4.5cqw;
	}

	.label {
		font-size: 9.5cqw;
		font-weight: 800;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--card-ink-soft);
		line-height: 1;
		display: none;
	}

	.epidemic .label {
		color: #f08a80;
	}

	.name {
		font-family: var(--font-display);
		font-weight: 700;
		line-height: 1.04;
		letter-spacing: -0.01em;
		overflow-wrap: anywhere;
		text-wrap: balance;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}

	.name.s {
		font-size: 17cqw;
	}

	.name.m {
		font-size: 15cqw;
	}

	.name.l {
		font-size: 13.2cqw;
	}

	.name.xl {
		font-size: 12cqw;
	}

	.epidemic .name {
		font-size: 15cqw;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: #ffe9e4;
	}

	.sub,
	.meta {
		display: none;
	}

	/* Larger cards reveal the finer print. */
	@container (min-width: 7.5rem) {
		.label {
			display: block;
			font-size: 6.4cqw;
			margin-bottom: 1cqw;
		}

		.sub {
			display: block;
			font-size: 7.4cqw;
			font-variant: small-caps;
			letter-spacing: 0.08em;
			color: var(--card-ink-soft);
			font-weight: 650;
		}

		.sub.effect {
			font-variant: normal;
			letter-spacing: 0;
			font-weight: 500;
			font-size: 6.9cqw;
			line-height: 1.28;
		}

		.epidemic .sub {
			color: #e7bdb7;
		}

		.meta {
			display: flex;
			flex-direction: column;
			font-size: 6.4cqw;
			line-height: 1.3;
			color: var(--card-ink-soft);
		}

		.name.s {
			font-size: 12cqw;
		}

		.name.m {
			font-size: 11cqw;
		}

		.name.l {
			font-size: 10cqw;
		}

		.name.xl {
			font-size: 9cqw;
		}
	}
</style>
