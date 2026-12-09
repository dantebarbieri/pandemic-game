<script lang="ts">
	import { untrack } from 'svelte';
	import { DISEASES, ROLE_INFO, markerPath } from '#lib/game/info.ts';
	import { cubeOffsets, layoutMap, nextCity, pawnOffsets, placeLabels, project, type Direction } from '#lib/game/map.ts';
	import { LAND_PATH } from '#lib/game/land.ts';
	import type { Highlight } from '#lib/game/log.ts';
	import { indexEdges, quadPath } from '#lib/fx/geometry.ts';
	import { computeHolds, shownCubes, shownLocation, shownStation } from '#lib/fx/holds.ts';
	import { fx } from '#lib/fx/player.svelte.ts';
	import { settled } from '#lib/fx/settled.svelte.ts';
	import { seatName } from '#lib/play/seating.ts';
	import { COLORS } from '#lib/play/types.ts';
	import type { CityId, GameEvent, MapCity, PlayerId, PlayerView } from '#lib/play/types.ts';
	import CubeGlyph from './fx/CubeGlyph.svelte';
	import FxLayer from './fx/FxLayer.svelte';
	import FxOverlay from './fx/FxOverlay.svelte';
	import MapDefs from './fx/MapDefs.svelte';
	import PawnGlyph from './fx/PawnGlyph.svelte';
	import StationGlyph from './fx/StationGlyph.svelte';

	interface Props {
		cities: MapCity[];
		view: PlayerView;
		names: readonly string[];
		/** Cities that can be picked right now; they become focusable buttons. */
		selectable?: ReadonlySet<CityId>;
		pickLabel?: (id: CityId) => string;
		onpick?: (id: CityId) => void;
		highlights?: ReadonlyMap<CityId, Highlight>;
		/** A city to ring (e.g. while hovering a card in hand). */
		emphasis?: CityId | null;
		/** The newest batch of events; each batch is played as effects exactly once. */
		lastEvents?: readonly GameEvent[];
	}

	let {
		cities,
		view,
		names,
		selectable = new Set<CityId>(),
		pickLabel = (id) => cities[id]?.name ?? '',
		onpick,
		highlights = new Map<CityId, Highlight>(),
		emphasis = null,
		lastEvents = []
	}: Props = $props();

	const layout = $derived(layoutMap(cities));
	const W = $derived(layout.width);
	const H = $derived(layout.height);
	const edgeIndex = $derived(indexEdges(layout.edges));

	const lons = [-120, -90, -60, -30, 0, 30, 60, 90, 120, 150];
	const lats = [60, 30, 0, -30];
	const grid = $derived({
		v: lons.map((l) => project(0, l).x),
		h: lats.map((l) => project(l, 0).y)
	});

	let zoom = $state(1);
	let scroller = $state<HTMLDivElement>();
	let hover = $state<CityId | null>(null);

	const labels = $derived(placeLabels(cities, layout.points, 17, zoom));

	// The board waits for effects that are about to play, so it never shows the end of a move early.
	const holds = $derived(computeHolds(fx.pending, fx.active, view));

	const dropping = $derived(
		new Set(
			fx.active.flatMap((c) => (c.kind === 'drop' ? [`${c.city}:${COLORS.indexOf(c.color)}:${c.index}`] : []))
		)
	);
	const stamping = $derived(new Set(fx.active.flatMap((c) => (c.kind === 'station' ? [c.city] : []))));

	const seatsAt = $derived.by(() => {
		const map = new Map<CityId, PlayerId[]>();
		view.players.forEach((_, seat) => {
			if (holds.gliding.has(seat)) return;
			const loc = shownLocation(holds, view, seat);
			const list = map.get(loc);
			if (list) list.push(seat);
			else map.set(loc, [seat]);
		});
		return map;
	});

	// Descriptions speak about the real state, not what an effect is still revealing.
	const truePawnsAt = $derived.by(() => {
		const map = new Map<CityId, PlayerId[]>();
		view.players.forEach((p, seat) => {
			const list = map.get(p.location);
			if (list) list.push(seat);
			else map.set(p.location, [seat]);
		});
		return map;
	});

	const selectableList = $derived([...selectable]);

	const neighbours = $derived(hover === null ? new Set<CityId>() : new Set(cities[hover]?.adjacent ?? []));

	// Labels that overlap another label or dot stay hidden until they matter.
	const alwaysLabelled = $derived.by(() => {
		const ids = new Set<CityId>(view.players.map((p) => p.location));
		if (selectable.size <= 14) for (const id of selectable) ids.add(id);
		if (emphasis !== null) ids.add(emphasis);
		for (const id of highlights.keys()) ids.add(id);
		return ids;
	});
	const visibleLabels = $derived(cities.filter((c) => !labels[c.id].clash || alwaysLabelled.has(c.id)));
	const hoverLabel = $derived(hover !== null && labels[hover]?.clash ? hover : null);

	const settledFx = settled(() => view.outcome !== null);
	const lost = $derived(view.outcome !== null && view.outcome !== 'Won' && settledFx.ready);

	// Batches already shown when this map mounts are history (a reload, a deep link); only a map that
	// mounts again in the same page, like the local pass-and-play hand-over, plays what it has missed.
	const mountedBefore = fx.attach();

	function ingest(events: readonly GameEvent[], initial: boolean) {
		if (events.length === 0) return;
		if (initial && !mountedBefore) fx.markSeen(events);
		else fx.offer(events, { cities, view, points: layout.points });
	}

	untrack(() => ingest(lastEvents, true));
	$effect(() => {
		const events = lastEvents;
		untrack(() => ingest(events, false));
	});

	function setZoom(next: number) {
		zoom = Math.min(3, Math.max(1, Math.round(next * 4) / 4));
	}

	function centerOnPawn() {
		const seat = view.viewer ?? view.turn;
		const loc = view.players[seat]?.location;
		if (loc === undefined || !scroller) return;
		const p = layout.points[loc];
		const el = scroller;
		el.scrollTo({
			left: (p.x / W) * el.scrollWidth - el.clientWidth / 2,
			top: (p.y / H) * el.scrollHeight - el.clientHeight / 2
		});
	}

	function describe(id: CityId): string {
		const city = cities[id];
		const state = view.cities[id];
		if (!city || !state) return '';
		const parts = [`${city.name}, ${DISEASES[city.color].name} region`];
		const cubes = COLORS.flatMap((c, i) =>
			state.cubes[i] > 0 ? [`${state.cubes[i]} ${DISEASES[c].name.toLowerCase()}`] : []
		);
		parts.push(cubes.length ? `cubes: ${cubes.join(', ')}` : 'no cubes');
		if (state.station) parts.push('research station');
		const here = truePawnsAt.get(id);
		if (here?.length) {
			parts.push(
				`pawns: ${here.map((s) => `${seatName(names, s)} (${ROLE_INFO[view.players[s].role].name})`).join(', ')}`
			);
		}
		return parts.join('; ');
	}

	function ringClass(id: CityId): string | null {
		if (holds.waiting.has(id)) return null;
		return highlights.get(id) ?? null;
	}

	const ARROWS: Record<string, Direction> = {
		ArrowLeft: 'left',
		ArrowRight: 'right',
		ArrowUp: 'up',
		ArrowDown: 'down'
	};

	function focusPick(id: CityId) {
		scroller?.querySelector<SVGElement>(`[data-pick="${id}"]`)?.focus();
	}

	function pickKey(e: KeyboardEvent, id: CityId) {
		const dir = ARROWS[e.key];
		if (dir) {
			const next = nextCity(layout.points, id, dir, selectableList);
			if (next !== null) {
				e.preventDefault();
				focusPick(next);
			}
			return;
		}
		if (e.key === 'Enter' || e.key === ' ') {
			e.preventDefault();
			onpick?.(id);
		}
	}

	function cubeSlots(id: CityId, ci: number) {
		return cubeOffsets(ci, shownCubes(holds, view, id, ci));
	}

	function crowded(id: CityId): boolean {
		return COLORS.some((_, ci) => shownCubes(holds, view, id, ci) >= 3);
	}
</script>

<div class="wrap">
	<div class="tools">
		<button type="button" class="btn small" onclick={() => setZoom(zoom - 0.5)} disabled={zoom <= 1} aria-label="Zoom out">−</button>
		<button type="button" class="btn small" onclick={() => setZoom(zoom + 0.5)} disabled={zoom >= 3} aria-label="Zoom in">+</button>
		<button type="button" class="btn small" onclick={centerOnPawn}>Find pawn</button>
		<span class="muted hint">Dashed purple lines wrap around the map edges.</span>
	</div>
	<div class="stage" onpointerdowncapture={() => fx.busy && fx.skip()} role="presentation">
		<div class="scroller" class:lost bind:this={scroller}>
			<svg
				viewBox="0 0 {W} {H}"
				role="group"
				aria-label="World map of 48 cities"
				style:width="{zoom * 100}%"
				style:min-width="{zoom * 1000}px"
			>
				<MapDefs />
				<rect width={W} height={H} fill="url(#fxm-sea)" />
				<rect width={W} height={H} fill="url(#fxm-sea-glow)" />

				<g class="grid" aria-hidden="true">
					{#each grid.v as x (x)}
						<line x1={x} y1="0" x2={x} y2={H} />
					{/each}
					{#each grid.h as y (y)}
						<line x1="0" y1={y} x2={W} y2={y} />
					{/each}
				</g>

				<g aria-hidden="true">
					<path d={LAND_PATH} class="land-halo" />
					<path d={LAND_PATH} fill="url(#fxm-land)" />
					<path d={LAND_PATH} class="land-rim" clip-path="url(#fxm-land-clip)" />
					<path d={LAND_PATH} class="land-coast" />
				</g>

				<g aria-hidden="true" pointer-events="none">
					{#each cities as city (city.id)}
						{@const p = layout.points[city.id]}
						<circle cx={p.x} cy={p.y} r="46" fill="url(#fxm-glow-{city.color.toLowerCase()})" />
					{/each}
				</g>

				<g class="routes" aria-hidden="true">
					{#each layout.edges as e (`${e.a}-${e.b}`)}
						{@const lit = hover !== null && (e.a === hover || e.b === hover)}
						{#each e.curves as q, i (i)}
							<path d={quadPath(q)} class="route" class:wrap={e.wrap} class:lit />
						{/each}
					{/each}
				</g>

				<rect width={W} height={H} fill="url(#fxm-vignette)" pointer-events="none" aria-hidden="true" />

				{#each cities as city (city.id)}
					{@const p = layout.points[city.id]}
					{@const info = DISEASES[city.color]}
					{@const ring = ringClass(city.id)}
					{@const station = shownStation(holds, view, city.id)}
					<g
						transform="translate({p.x} {p.y})"
						role="img"
						aria-label={describe(city.id)}
						class="node"
						class:hot={hover === city.id}
					>
						{#if ring}
							<circle r="24" class="ring {ring}" />
						{/if}
						{#if emphasis === city.id}
							<circle r="28" class="ring emphasis" />
						{/if}
						{#if crowded(city.id)}
							<circle r="19" class="danger" />
						{/if}
						{#if neighbours.has(city.id)}
							<circle r="17" class="neighbour" />
						{/if}
						<circle r="15" class="body-halo" style="fill: {info.cssVar}" />
						<path d={markerPath(info.shape, 0, 0, 11.5)} fill={info.cssVar} class="body" />
						<path d={markerPath(info.shape, 0, -2.2, 6.2)} class="shine" />
						<text y="3.9" text-anchor="middle" class="letter" fill={info.ink}>{info.letter}</text>

						{#each COLORS as color, ci (color)}
							{#each cubeSlots(city.id, ci) as o, k (k)}
								<CubeGlyph {color} x={o.x} y={o.y} dropping={dropping.has(`${city.id}:${ci}:${k}`)} />
							{/each}
						{/each}

						{#if station}
							<StationGlyph x={12.5} y={11.5} stamping={stamping.has(city.id)} />
						{/if}
						<circle
							r="17"
							class="hit"
							role="presentation"
							onpointerenter={() => (hover = city.id)}
							onpointerleave={() => (hover = hover === city.id ? null : hover)}
						/>
					</g>
				{/each}

				<g class="labels" aria-hidden="true" pointer-events="none">
					{#each visibleLabels as city (city.id)}
						{@const l = labels[city.id]}
						<text x={l.x} y={l.y} text-anchor={l.anchor} font-size={l.font} class="name" class:here={truePawnsAt.has(city.id)}>{city.name}</text>
					{/each}
					{#if hoverLabel !== null}
						{@const l = labels[hoverLabel]}
						<text x={l.x} y={l.y} text-anchor={l.anchor} font-size={l.font} class="name hovered">{cities[hoverLabel].name}</text>
					{/if}
				</g>

				<g aria-hidden="true" pointer-events="none">
					{#each [...seatsAt] as [id, seats] (id)}
						{@const p = layout.points[id]}
						{@const offsets = pawnOffsets(seats.length)}
						{#each seats as seat, i (seat)}
							<PawnGlyph
								role={view.players[seat].role}
								{seat}
								x={p.x + offsets[i].x}
								y={p.y + offsets[i].y}
								you={seat === view.viewer}
								active={seat === view.turn && view.outcome === null}
							/>
						{/each}
					{/each}
				</g>

				<FxLayer {cities} {layout} {view} edges={edgeIndex} />

				{#each selectableList as id (id)}
					{@const p = layout.points[id]}
					<circle
						cx={p.x}
						cy={p.y}
						r="21"
						class="pick"
						role="button"
						tabindex="0"
						data-pick={id}
						aria-label={pickLabel(id)}
						onclick={() => onpick?.(id)}
						onkeydown={(e) => pickKey(e, id)}
						onfocus={() => (hover = id)}
						onblur={() => (hover = hover === id ? null : hover)}
						onpointerenter={() => (hover = id)}
						onpointerleave={() => (hover = hover === id ? null : hover)}
					/>
				{/each}
			</svg>
		</div>
		<FxOverlay outbreaks={holds.outbreaks} />
	</div>
</div>

<style>
	.wrap {
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
	}

	.tools {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		flex-wrap: wrap;
	}

	.hint {
		font-size: 0.78rem;
	}

	.stage {
		--fx-sea-a: #0e1c2e;
		--fx-sea-b: #070e17;
		--fx-sea-glow: #1f4d78;
		--fx-land: #1a2a3b;
		--fx-land-hi: #27405a;
		--fx-coast: #6b95bf;
		--fx-coast-glow: #3a78b5;
		--fx-grid: rgba(130, 170, 220, 0.1);
		--fx-vignette: #02050a;
		--fx-label: #eaf0f8;
		--fx-label-halo: rgba(5, 11, 19, 0.92);
		--fx-route: #6f8aae;
		--fx-route-lit: var(--accent);
		--fx-blue: #4c9bff;
		--fx-yellow: #ffd23f;
		--fx-black: #aeb7d6;
		--fx-red: #ff5a50;
		position: relative;
		border: 1px solid var(--border);
		border-radius: 14px;
		overflow: hidden;
		background: var(--fx-sea-b);
		isolation: isolate;
	}

	:global(:root[data-theme='light']) .stage {
		--fx-sea-a: #d6e6ec;
		--fx-sea-b: #bcd3de;
		--fx-sea-glow: #f4fbff;
		--fx-land: #e6dcb9;
		--fx-land-hi: #f4edd2;
		--fx-coast: #a2905a;
		--fx-coast-glow: #c5b172;
		--fx-grid: rgba(60, 100, 130, 0.14);
		--fx-vignette: #6d8793;
		--fx-label: #1d2733;
		--fx-label-halo: rgba(250, 247, 236, 0.92);
		--fx-route: #7a7560;
		--fx-blue: #1f6fe0;
		--fx-yellow: #d99a00;
		--fx-black: #3b4058;
		--fx-red: #d8352c;
	}

	.scroller {
		overflow: auto;
		max-height: 75vh;
		transition: filter 1.4s ease;
	}

	.scroller.lost {
		filter: saturate(0.45) brightness(0.86);
	}

	svg {
		display: block;
		height: auto;
	}

	.grid line {
		stroke: var(--fx-grid);
		stroke-width: 1;
		stroke-dasharray: 2 7;
	}

	.land-halo {
		fill: none;
		stroke: var(--fx-coast-glow);
		stroke-width: 12;
		stroke-linejoin: round;
		opacity: 0.16;
	}

	.land-rim {
		fill: none;
		stroke: var(--fx-coast);
		stroke-width: 7;
		stroke-linejoin: round;
		opacity: 0.28;
	}

	.land-coast {
		fill: none;
		stroke: var(--fx-coast);
		stroke-width: 1.1;
		stroke-linejoin: round;
		opacity: 0.85;
	}

	.route {
		fill: none;
		stroke: var(--fx-route);
		stroke-width: 1.5;
		stroke-linecap: round;
		opacity: 0.62;
		transition:
			stroke 0.15s,
			opacity 0.15s;
	}

	.route.wrap {
		stroke: var(--edge-wrap);
		stroke-width: 1.8;
		stroke-dasharray: 7 5;
		opacity: 0.85;
	}

	.route.lit {
		stroke: var(--fx-route-lit);
		stroke-width: 2.6;
		opacity: 1;
	}

	.body-halo {
		opacity: 0.28;
		pointer-events: none;
	}

	.body {
		stroke: var(--cube-stroke);
		stroke-width: 1.6;
		stroke-linejoin: round;
		pointer-events: none;
	}

	.shine {
		fill: #fff;
		opacity: 0.22;
		pointer-events: none;
	}

	.hot .body {
		stroke: var(--accent);
		stroke-width: 2.2;
	}

	.hit {
		fill: transparent;
	}

	.letter {
		font-size: 10px;
		font-weight: 800;
		pointer-events: none;
	}

	.name {
		fill: var(--fx-label);
		stroke: var(--fx-label-halo);
		stroke-width: 4px;
		paint-order: stroke;
		stroke-linejoin: round;
		font-weight: 600;
		pointer-events: none;
	}

	.name.here,
	.name.hovered {
		font-weight: 800;
	}

	.name.hovered {
		stroke-width: 5px;
	}

	.ring {
		fill: none;
		stroke-width: 3;
	}

	.ring.outbreak {
		stroke: var(--bad);
		stroke-width: 4;
	}

	.ring.epidemic {
		stroke: #c06cff;
		stroke-width: 4;
		stroke-dasharray: 3 3;
	}

	.ring.infect {
		stroke: var(--warn);
	}

	.ring.move,
	.ring.station,
	.ring.treat {
		stroke: var(--good);
		stroke-width: 2.4;
	}

	.ring.emphasis {
		stroke: var(--link);
		stroke-width: 3;
	}

	.danger {
		fill: none;
		stroke: var(--bad);
		stroke-width: 1.6;
		stroke-dasharray: 3 3;
		opacity: 0.85;
	}

	.neighbour {
		fill: none;
		stroke: var(--accent);
		stroke-width: 1.4;
		opacity: 0.75;
	}

	.pick {
		fill: color-mix(in srgb, var(--accent) 16%, transparent);
		stroke: var(--accent);
		stroke-width: 2.6;
		stroke-dasharray: 6 4;
		cursor: pointer;
	}

	.pick:hover,
	.pick:focus-visible {
		fill: color-mix(in srgb, var(--accent) 38%, transparent);
		outline: none;
		stroke: #fff;
		stroke-width: 4;
		stroke-dasharray: none;
	}
</style>
