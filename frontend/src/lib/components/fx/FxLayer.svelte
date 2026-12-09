<svelte:options namespace="svg" />

<script lang="ts">
	import { DISEASES, markerPath } from '#lib/game/info.ts';
	import type { EdgeLine, MapLayout, PathSample, Point } from '#lib/game/map.ts';
	import { colorKey, pawnSlot, routePath, routeSamples } from '#lib/fx/geometry.ts';
	import { fx } from '#lib/fx/player.svelte.ts';
	import { motion } from '#lib/motion.svelte.ts';
	import type { CityId, Color, MapCity, PlayerView } from '#lib/play/types.ts';
	import CubeGlyph from './CubeGlyph.svelte';
	import PawnGlyph from './PawnGlyph.svelte';
	import StationGlyph from './StationGlyph.svelte';
	import { cubeOffsets } from '#lib/game/map.ts';
	import { COLORS } from '#lib/play/types.ts';

	interface Props {
		cities: readonly MapCity[];
		layout: MapLayout;
		view: PlayerView;
		edges: ReadonlyMap<string, EdgeLine>;
	}

	let { cities, layout, view, edges }: Props = $props();

	const DECK = $derived(layout.deck);
	const SPARKS = [
		[-14, -10, 0.9],
		[13, -4, 1.15],
		[-4, 14, 0.8],
		[18, 12, 0.7]
	] as const;

	const locations = $derived(view.players.map((p) => p.location));
	const deckShown = $derived(
		!motion.reduced && (fx.active.some((c) => c.kind === 'card') || fx.pending.some((c) => c.kind === 'card'))
	);

	const pt = (id: CityId): Point => layout.points[id] ?? { x: 0, y: 0 };
	/** False for cities on the far side of the globe: their effects are not drawn. */
	const shown = (id: CityId | null): boolean => id === null || layout.visible[id] !== false;
	const var_ = (color: Color) => `--c: var(--fx-${colorKey(color)})`;

	interface Glide {
		samples: PathSample[];
		from: Point;
		to: Point;
		dur: number;
	}

	function glide(node: SVGGElement, p: Glide) {
		if (motion.reduced) return;
		const frames = p.samples.map((s, i, all) => {
			const offset = i === 0 ? 0 : i === all.length - 1 ? 1 : Math.max(0, Math.min(1, s.offset));
			const x = s.x + p.from.x + (p.to.x - p.from.x) * s.offset;
			const y = s.y + p.from.y + (p.to.y - p.from.y) * s.offset;
			return { offset, transform: `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)` };
		});
		for (let i = 1; i < frames.length; i++) frames[i].offset = Math.max(frames[i].offset, frames[i - 1].offset);
		const animation = node.animate(frames, { duration: p.dur, easing: 'cubic-bezier(0.45, 0, 0.25, 1)', fill: 'both' });
		return { destroy: () => animation.cancel() };
	}

	interface GlobeGlide {
		from: CityId;
		to: CityId;
		dur: number;
		slotFrom: Point;
		slotTo: Point;
	}

	const easeGlide = (t: number) => (t < 0.5 ? 2 * t * t : 1 - Math.pow(-2 * t + 2, 2) / 2);

	/** On the globe the route moves with every turn of the globe, so the pawn follows it frame by frame. */
	function glideGlobe(node: SVGGElement, p: GlobeGlide) {
		if (motion.reduced) return;
		const started = performance.now();
		let raf = 0;
		const place = (t: number) => {
			const samples = routeSamples(layout, cities, edges, p.from, p.to);
			const at = easeGlide(t) * (samples.length - 1);
			const i = Math.min(samples.length - 2, Math.floor(at));
			const a = samples[i];
			const b = samples[i + 1];
			const k = at - i;
			const e = easeGlide(t);
			const x = a.x + (b.x - a.x) * k + p.slotFrom.x + (p.slotTo.x - p.slotFrom.x) * e;
			const y = a.y + (b.y - a.y) * k + p.slotFrom.y + (p.slotTo.y - p.slotFrom.y) * e;
			node.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`;
			node.style.opacity = a.hidden && b.hidden ? '0' : '1';
		};
		const frame = (now: number) => {
			const t = Math.min(1, (now - started) / p.dur);
			place(t);
			if (t < 1) raf = requestAnimationFrame(frame);
		};
		place(0);
		raf = requestAnimationFrame(frame);
		return { destroy: () => cancelAnimationFrame(raf) };
	}

	function glideFor(cue: { from: CityId; to: CityId; player: number; dur: number }) {
		const before = locations.map((loc, s) => (s === cue.player ? cue.from : loc));
		const after = locations.map((loc, s) => (s === cue.player ? cue.to : loc));
		return {
			from: pawnSlot(before, cue.player, cue.from),
			to: pawnSlot(after, cue.player, cue.to)
		};
	}

	function trailPath(from: CityId, to: CityId): string {
		return routePath(layout, cities, edges, from, to);
	}

	function cardLabel(name: string): { text: string; size: number } {
		return { text: name, size: name.length > 9 ? 6.4 : name.length > 7 ? 7.4 : 8.4 };
	}
</script>

<g class="fx" pointer-events="none" aria-hidden="true">
	{#if deckShown}
		<g class="deck" transform="translate({DECK.x} {DECK.y})">
			{#each [2, 1, 0] as k (k)}
				<rect x={-17 + k * 1.6} y={-23 + k * 1.6} width="34" height="46" rx="4.5" class="back" />
			{/each}
			<path d="M0 -9L7 0L0 9L-7 0Z" class="back-mark" transform="translate(0 0)" />
			<circle r="2.2" class="back-dot" />
			<text y="38" text-anchor="middle" class="deck-label">Infection deck</text>
		</g>
	{/if}

	{#each fx.active as cue (cue.id)}
		{#if cue.kind === 'glide'}
			{@const slots = glideFor(cue)}
			{@const player = view.players[cue.player]}
			{#if layout.globe}
				{#if shown(cue.from) || shown(cue.to)}
					<path d={trailPath(cue.from, cue.to)} pathLength="1" class="trail" style="--dur: {cue.dur}ms" />
					{#if player}
						<g use:glideGlobe={{ from: cue.from, to: cue.to, dur: cue.dur, slotFrom: slots.from, slotTo: slots.to }}>
							<PawnGlyph role={player.role} seat={cue.player} you={cue.player === view.viewer} active={cue.player === view.turn} lifted />
						</g>
					{/if}
				{/if}
			{:else}
				{@const g = {
					samples: routeSamples(layout, cities, edges, cue.from, cue.to),
					from: slots.from,
					to: slots.to,
					dur: cue.dur
				}}
				<path d={trailPath(cue.from, cue.to)} pathLength="1" class="trail" style="--dur: {cue.dur}ms" />
				{#if player}
					<g use:glide={g} style="transform: translate({pt(cue.from).x + g.from.x}px, {pt(cue.from).y + g.from.y}px)">
						<PawnGlyph role={player.role} seat={cue.player} you={cue.player === view.viewer} active={cue.player === view.turn} lifted />
					</g>
				{/if}
			{/if}
		{:else if cue.kind === 'station' && shown(cue.city)}
			{@const p = pt(cue.city)}
			<circle cx={p.x} cy={p.y} r="12" class="ring gold" style="--dur: {cue.dur}ms" />
			{#if cue.removedFrom !== null && shown(cue.removedFrom)}
				{@const q = pt(cue.removedFrom)}
				<StationGlyph x={q.x + 12.5} y={q.y + 11.5} leaving />
			{/if}
		{:else if cue.kind === 'pop' && shown(cue.city)}
			{@const p = pt(cue.city)}
			{#each cubeOffsets(COLORS.indexOf(cue.color), 3) .slice(cue.from, cue.from + cue.count) as o, k (k)}
				<g class="pop" style="--dur: {cue.dur}ms">
					<CubeGlyph color={cue.color} x={p.x + o.x} y={p.y + o.y} />
				</g>
			{/each}
		{:else if cue.kind === 'card' && shown(cue.city)}
			{@const p = pt(cue.city)}
			{@const city = cities[cue.city]}
			{@const label = cardLabel(city?.name ?? '')}
			<g class="fly-x" style="--dur: {cue.dur}ms; --x0: {DECK.x}px; --x1: {p.x}px">
				<g class="fly-y" style="--y0: {DECK.y}px; --y1: {p.y - 8}px">
					<g class="card">
						<g class="face back-face">
							<rect x="-17" y="-23" width="34" height="46" rx="4.5" class="back" />
							<path d="M0 -9L7 0L0 9L-7 0Z" class="back-mark" />
						</g>
						<g class="face front-face">
							<rect x="-17" y="-23" width="34" height="46" rx="4.5" class="front" class:epi={cue.epidemic} />
							{#if cue.epidemic}
								<rect x="-17" y="-23" width="34" height="13" rx="4.5" class="band epidemic" />
								<text y="-13.4" text-anchor="middle" class="band-text">Epidemic</text>
								<text y="9" text-anchor="middle" class="bang">!</text>
								<text y="19" text-anchor="middle" class="ctext" style="font-size: {label.size}px">{label.text}</text>
							{:else if city}
								<rect x="-17" y="-23" width="34" height="13" rx="4.5" fill={DISEASES[city.color].cssVar} />
								<path d={markerPath(DISEASES[city.color].shape, 0, -16.5, 3.6)} fill={DISEASES[city.color].ink} />
								<text y="6" text-anchor="middle" class="ctext" style="font-size: {label.size}px">{label.text}</text>
								<path d="M-9 14H9" class="rule" />
							{/if}
						</g>
					</g>
				</g>
			</g>
			<g style={var_(city?.color ?? 'Blue')}>
				<circle cx={p.x} cy={p.y} r="12" class="ring land" style="--dur: {cue.dur}ms" />
			</g>
		{:else if cue.kind === 'ripple' && shown(cue.city)}
			{@const p = pt(cue.city)}
			<g style="{var_(cue.color)}; --dur: {cue.dur}ms">
				<circle cx={p.x} cy={p.y} r="30" fill="url(#fxm-flash-{colorKey(cue.color)})" class="flash" />
				<circle cx={p.x} cy={p.y} r="11" class="ring wave" />
				<circle cx={p.x} cy={p.y} r="11" class="ring wave late" />
			</g>
		{:else if cue.kind === 'travel' && (shown(cue.from) || shown(cue.to))}
			{@const d = trailPath(cue.from, cue.to)}
			<g style="{var_(cue.color)}; --dur: {cue.dur}ms">
				<path {d} pathLength="1" class="comet wide" />
				<path {d} pathLength="1" class="comet core" />
			</g>
		{:else if cue.kind === 'shield' && shown(cue.city)}
			{@const p = pt(cue.city)}
			<g transform="translate({p.x} {p.y})" style="{var_(cue.color)}; --dur: {cue.dur}ms">
				<g class="shield">
					<path d="M0 -13L10 -9V1C10 8 4.5 12.5 0 15C-4.5 12.5 -10 8 -10 1V-9Z" class="shield-body" />
					<path d="M-4.2 1.2L-1 4.4L5 -2.8" class="shield-tick" />
				</g>
			</g>
		{:else if cue.kind === 'ping' && shown(cue.city)}
			{@const p = pt(cue.city)}
			<g style={cue.color ? var_(cue.color) : '--c: var(--accent)'}>
				<circle cx={p.x} cy={p.y} r="12" class="ring gold" style="--dur: {cue.dur}ms" />
				<circle cx={p.x} cy={p.y} r="12" class="ring gold late" style="--dur: {cue.dur}ms" />
			</g>
		{:else if cue.kind === 'burst' && shown(cue.city)}
			{@const p = pt(cue.city)}
			<g style="{var_(cue.color)}; --dur: {cue.dur}ms">
				<circle cx={p.x} cy={p.y} r="46" fill="url(#fxm-flash-{colorKey(cue.color)})" class="flash big" />
				<circle cx={p.x} cy={p.y} r="11" class="ring wave big" />
				<circle cx={p.x} cy={p.y} r="11" class="ring wave big late" />
				<g transform="translate({p.x} {p.y})">
					{#each Array.from({ length: 14 }, (_, i) => i) as i (i)}
						<g style="--a: {i * (360 / 14)}deg; --r: {52 + (i % 3) * 16}px; --s: {0.7 + (i % 4) * 0.2}">
							<circle r="2.6" class="spark-dot" style="animation-delay: {(i % 5) * 30}ms" />
						</g>
					{/each}
				</g>
			</g>
		{:else if cue.kind === 'shimmer'}
			{#each cities.filter((c) => c.color === cue.color && shown(c.id)) as c, n (c.id)}
				{@const p = pt(c.id)}
				<g style="{var_(cue.color)}; --dur: {cue.dur}ms">
					<circle cx={p.x} cy={p.y} r="42" fill="url(#fxm-glow-{colorKey(cue.color)})" class="calm" style="animation-delay: {n * 70}ms" />
					{#each SPARKS as s, k (k)}
						<g transform="translate({p.x + s[0] * 1.5} {p.y + s[1] * 1.5})">
							<path d="M0 -6L1.6 -1.6L6 0L1.6 1.6L0 6L-1.6 1.6L-6 0L-1.6 -1.6Z" class="twinkle" style="--k: {s[2]}; animation-delay: {n * 90 + k * 180}ms" />
						</g>
					{/each}
				</g>
			{/each}
		{/if}
	{/each}
</g>

<style>
	.fx {
		--fx-ink: #101722;
	}

	.deck {
		animation: fade-in 260ms ease-out both;
	}

	.back {
		fill: #16324f;
		stroke: #e9c46a;
		stroke-width: 1.4;
	}

	.back-mark {
		fill: none;
		stroke: #e9c46a;
		stroke-width: 1.4;
	}

	.back-dot {
		fill: #e9c46a;
	}

	.deck-label {
		font-size: 9px;
		font-weight: 700;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		fill: var(--fx-label, #dfe8f4);
		paint-order: stroke;
		stroke: var(--fx-label-halo, rgba(8, 16, 28, 0.85));
		stroke-width: 3px;
	}

	.trail {
		fill: none;
		stroke: var(--accent);
		stroke-width: 3;
		stroke-linecap: round;
		stroke-dasharray: 1;
		opacity: 0.75;
		animation: trail var(--dur) ease-in-out both;
	}

	.pop {
		transform-box: fill-box;
		transform-origin: center;
		animation: pop var(--dur) ease-out both;
	}

	.fly-x {
		animation: fly-x var(--dur) cubic-bezier(0.45, 0, 0.3, 1) both;
	}

	.fly-y {
		animation: fly-y var(--dur) cubic-bezier(0.2, 0.6, 0.4, 1) both;
	}

	.card {
		animation: card-scale var(--dur) ease-in-out both;
	}

	.face {
		transform-box: fill-box;
		transform-origin: center;
	}

	.back-face {
		animation: flip-out var(--dur) linear both;
	}

	.front-face {
		animation: flip-in var(--dur) linear both;
	}

	.front {
		fill: #f6efdc;
		stroke: #1b2330;
		stroke-width: 1.2;
	}

	.front.epi {
		fill: #fde7e4;
		stroke: #7b1710;
	}

	.band.epidemic {
		fill: #c0392b;
	}

	.band-text {
		font-size: 6.2px;
		font-weight: 800;
		fill: #fff;
		letter-spacing: 0.04em;
		text-transform: uppercase;
	}

	.bang {
		font-size: 22px;
		font-weight: 900;
		fill: #c0392b;
	}

	.ctext {
		font-weight: 800;
		fill: #1b2330;
	}

	.rule {
		stroke: #1b2330;
		stroke-width: 1;
		opacity: 0.35;
	}

	.ring {
		fill: none;
		stroke: var(--c, var(--accent));
		stroke-width: 2.6;
		transform-box: fill-box;
		transform-origin: center;
	}

	.ring.gold {
		stroke: var(--accent);
		animation: ring-soft var(--dur) ease-out both;
	}

	.ring.land {
		stroke-width: 2.2;
		opacity: 0;
		animation: ring-land var(--dur) ease-out both;
	}

	.ring.wave {
		stroke-width: 3.2;
		animation: ring-wave var(--dur) cubic-bezier(0.1, 0.6, 0.3, 1) both;
	}

	.ring.late {
		animation-delay: 200ms;
	}

	.ring.big {
		stroke-width: 3.6;
	}

	.flash {
		transform-box: fill-box;
		transform-origin: center;
		animation: flash var(--dur) ease-out both;
	}

	.comet {
		fill: none;
		stroke: var(--c);
		stroke-linecap: round;
		stroke-dasharray: 0.16 1.2;
		animation: comet var(--dur) cubic-bezier(0.4, 0, 0.6, 1) both;
	}

	.comet.wide {
		stroke-width: 7;
		opacity: 0.35;
	}

	.comet.core {
		stroke-width: 2.6;
		stroke: #fff;
	}

	.shield {
		transform-box: fill-box;
		transform-origin: center;
		animation: shield var(--dur) cubic-bezier(0.2, 0.9, 0.3, 1.2) both;
	}

	.shield-body {
		fill: rgba(255, 255, 255, 0.92);
		stroke: var(--c);
		stroke-width: 2.4;
		stroke-linejoin: round;
	}

	.shield-tick {
		fill: none;
		stroke: #1b2330;
		stroke-width: 2.2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.spark-dot {
		fill: #fff;
		stroke: var(--c);
		stroke-width: 1.2;
		animation: spark calc(var(--dur) * 0.7) cubic-bezier(0.1, 0.7, 0.3, 1) both;
		transform: rotate(var(--a)) translateX(0);
	}

	.calm {
		transform-box: fill-box;
		transform-origin: center;
		animation: calm calc(var(--dur) * 0.8) ease-in-out both;
	}

	.twinkle {
		fill: #fff;
		stroke: var(--c);
		stroke-width: 0.9;
		transform-box: fill-box;
		transform-origin: center;
		animation: twinkle 1500ms ease-in-out both;
	}

	@keyframes fade-in {
		from {
			opacity: 0;
		}
	}

	@keyframes trail {
		from {
			stroke-dashoffset: 1;
			opacity: 0.8;
		}
		65% {
			stroke-dashoffset: 0;
			opacity: 0.8;
		}
		to {
			stroke-dashoffset: 0;
			opacity: 0;
		}
	}

	@keyframes pop {
		to {
			opacity: 0;
			transform: translateY(-12px) scale(1.7);
		}
	}

	@keyframes fly-x {
		from {
			transform: translateX(var(--x0));
		}
		to {
			transform: translateX(var(--x1));
		}
	}

	@keyframes fly-y {
		from {
			transform: translateY(var(--y0));
		}
		to {
			transform: translateY(var(--y1));
		}
	}

	@keyframes card-scale {
		0% {
			opacity: 0;
			transform: scale(0.7) rotate(-8deg);
		}
		12% {
			opacity: 1;
		}
		40% {
			transform: scale(1.45) rotate(4deg);
		}
		85% {
			opacity: 1;
			transform: scale(0.95) rotate(0);
		}
		100% {
			opacity: 0;
			transform: scale(0.5);
		}
	}

	@keyframes flip-out {
		0%,
		30% {
			transform: scaleX(1);
		}
		48%,
		100% {
			transform: scaleX(0);
		}
	}

	@keyframes flip-in {
		0%,
		48% {
			transform: scaleX(0);
		}
		70%,
		100% {
			transform: scaleX(1);
		}
	}

	@keyframes ring-soft {
		from {
			opacity: 0.9;
			transform: scale(0.8);
		}
		to {
			opacity: 0;
			transform: scale(3);
		}
	}

	@keyframes ring-land {
		0%,
		60% {
			opacity: 0;
			transform: scale(0.8);
		}
		70% {
			opacity: 0.9;
		}
		100% {
			opacity: 0;
			transform: scale(2.4);
		}
	}

	@keyframes ring-wave {
		from {
			opacity: 0.95;
			transform: scale(0.6);
		}
		to {
			opacity: 0;
			transform: scale(7);
		}
	}

	@keyframes flash {
		from {
			opacity: 1;
			transform: scale(0.3);
		}
		55% {
			opacity: 0.6;
		}
		to {
			opacity: 0;
			transform: scale(2.8);
		}
	}

	@keyframes comet {
		from {
			stroke-dashoffset: 0.16;
		}
		to {
			stroke-dashoffset: -1.04;
		}
	}

	@keyframes shield {
		0% {
			opacity: 0;
			transform: scale(0.3);
		}
		25% {
			opacity: 1;
			transform: scale(1.15);
		}
		70% {
			opacity: 1;
			transform: scale(1);
		}
		100% {
			opacity: 0;
			transform: scale(1.1) translateY(-6px);
		}
	}

	@keyframes spark {
		from {
			opacity: 1;
			transform: rotate(var(--a)) translateX(0) scale(var(--s));
		}
		to {
			opacity: 0;
			transform: rotate(var(--a)) translateX(var(--r)) scale(0.2);
		}
	}

	@keyframes calm {
		0%,
		100% {
			opacity: 0;
			transform: scale(0.6);
		}
		50% {
			opacity: 1;
			transform: scale(1.15);
		}
	}

	@keyframes twinkle {
		0% {
			opacity: 0;
			transform: scale(0) rotate(0);
		}
		35% {
			opacity: 1;
			transform: scale(var(--k)) rotate(40deg);
		}
		100% {
			opacity: 0;
			transform: scale(0.2) translateY(-14px) rotate(90deg);
		}
	}
</style>
