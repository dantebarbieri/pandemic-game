<script lang="ts">
	import { onDestroy, untrack } from 'svelte';
	import { DISEASES, ROLE_INFO, markerPath } from '#lib/game/info.ts';
	import { cubeOffsets, layoutMap, nextCity, pawnOffsets, placeLabels, type Direction } from '#lib/game/map.ts';
	import type { Highlight } from '#lib/game/log.ts';
	import { cueCities } from '#lib/fx/focus.ts';
	import { indexEdges, quadPath } from '#lib/fx/geometry.ts';
	import { computeHolds, shownCubes, shownLocation, shownStation } from '#lib/fx/holds.ts';
	import { fx } from '#lib/fx/player.svelte.ts';
	import { settled } from '#lib/fx/settled.svelte.ts';
	import { flatFrame, type FlatProjectionId } from '#lib/map/flat.ts';
	import {
		GlobeLayouter,
		Turner,
		ZOOM_MAX,
		ZOOM_MIN,
		centerOf,
		clampZoom,
		dragRotation,
		framingPoint,
		leveled,
		rotationFor,
		turnBy,
		turnDuration,
		turnPath,
		turnTarget,
		type GlobeSize,
		type Rotation
	} from '#lib/map/globe.ts';
	import { PROJECTION_IDS, PROJECTION_LABELS, type ProjectionId } from '#lib/map/ids.ts';
	import { projection } from '#lib/map/projection.svelte.ts';
	import type { Point } from '#lib/map/types.ts';
	import { motion } from '#lib/motion.svelte.ts';
	import { seatName } from '#lib/play/seating.ts';
	import { COLORS } from '#lib/play/types.ts';
	import type { CityId, GameEvent, MapCity, PlayerId, PlayerView } from '#lib/play/types.ts';
	import CubeGlyph from './fx/CubeGlyph.svelte';
	import FxLayer from './fx/FxLayer.svelte';
	import FxOverlay from './fx/FxOverlay.svelte';
	import FxSkip from './fx/FxSkip.svelte';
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
		/** Cards that moving to a pickable city would discard; drawn as small colored cards. */
		pickCosts?: (id: CityId) => readonly CityId[];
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
		pickCosts = () => [],
		onpick,
		highlights = new Map<CityId, Highlight>(),
		emphasis = null,
		lastEvents = []
	}: Props = $props();

	projection.start();
	const mode = $derived(projection.id);
	const isGlobe = $derived(mode === 'globe');
	const uid = $props.id();

	let flatZoom = $state(1);
	let globeZoom = $state(ZOOM_MIN);
	const zoom = $derived(isGlobe ? globeZoom : flatZoom);

	let stage = $state<HTMLDivElement>();
	let scroller = $state<HTMLDivElement>();
	let svgEl = $state<SVGSVGElement>();
	let stageWidth = $state(0);
	let hover = $state<CityId | null>(null);

	function pawnCity(): CityId | undefined {
		return view.players[view.viewer ?? view.turn]?.location;
	}

	// Where the globe opens: on the viewer's pawn, so a first look is always on something relevant.
	let rot = $state.raw<Rotation>(
		untrack(() => {
			const home = cities[pawnCity() ?? -1];
			return home ? rotationFor(home.lon, home.lat) : rotationFor(15, 20);
		})
	);
	/** True for the frame after a drag, turn or zoom ends: the dots get extra iterations to settle. */
	let settle = $state(false);
	let dragging = $state(false);

	const globeSize = $derived<GlobeSize>(stageWidth > 0 && stageWidth < 640 ? 'compact' : 'wide');
	const layouter = new GlobeLayouter();
	const layout = $derived(
		isGlobe
			? layouter.layout(cities, { rot, zoom: globeZoom, size: globeSize }, settle)
			: layoutMap(cities, mode as FlatProjectionId)
	);
	const W = $derived(layout.width);
	const H = $derived(layout.height);
	const edgeIndex = $derived(indexEdges(layout.edges));
	const globeInfo = $derived(layout.kind === 'globe' ? (layout.globe ?? null) : null);
	const frame = $derived(isGlobe ? null : flatFrame(mode as FlatProjectionId));
	const outline = $derived(frame?.outlinePath() ?? null);
	const landPath = $derived(globeInfo ? globeInfo.landPath() : (frame?.landPath() ?? ''));
	const gridPath = $derived(globeInfo ? globeInfo.graticulePath() : (frame?.graticulePath() ?? ''));
	const center = $derived(centerOf(rot));
	const round1 = (n: number) => Math.round(n * 10) / 10;

	const labels = $derived(
		isGlobe || flatZoom === 1
			? layout.labels
			: placeLabels(cities, layout.points, { width: W, height: H, zoom: flatZoom })
	);

	const flatPoints = $derived(layoutMap(cities, 'classic').points);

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
	// On the globe only cities on the near side can be picked; the rest are counted in a hint.
	const pickIds = $derived(selectableList.filter((id) => layout.visible[id] !== false));
	const farCount = $derived(isGlobe ? selectableList.length - pickIds.length : 0);

	const neighbors = $derived(hover === null ? new Set<CityId>() : new Set(cities[hover]?.adjacent ?? []));

	// Labels that overlap another label or dot stay hidden until they matter.
	const alwaysLabeled = $derived.by(() => {
		const ids = new Set<CityId>(view.players.map((p) => p.location));
		if (selectable.size <= 14) for (const id of selectable) ids.add(id);
		if (emphasis !== null) ids.add(emphasis);
		for (const id of highlights.keys()) ids.add(id);
		return ids;
	});
	const visibleLabels = $derived(
		cities.filter((c) => !labels[c.id].hidden && (!labels[c.id].clash || alwaysLabeled.has(c.id)))
	);
	const hoverLabel = $derived(hover !== null && !labels[hover]?.hidden && labels[hover]?.clash ? hover : null);

	const settledFx = settled(() => view.outcome !== null);
	const lost = $derived(view.outcome !== null && view.outcome !== 'Won' && settledFx.ready);

	// Batches already shown when this map mounts are history (a reload, a deep link); only a map that
	// mounts again in the same page plays what it has missed.
	const mountedBefore = fx.attach();

	function ingest(events: readonly GameEvent[], initial: boolean) {
		if (events.length === 0) return;
		if (initial && !mountedBefore) fx.markSeen(events);
		else fx.offer(events, { cities, view, points: flatPoints });
	}

	untrack(() => ingest(lastEvents, true));
	$effect(() => {
		const events = lastEvents;
		untrack(() => ingest(events, false));
	});

	const turner = new Turner();
	/** Where the turn in progress ends, so quick key presses add up instead of restarting. */
	let aim: Rotation | null = null;
	let lastDragAt = -Infinity;

	onDestroy(() => {
		turner.cancel();
		if (frameId) cancelAnimationFrame(frameId);
	});

	function setZoom(next: number) {
		const stepped = Math.round(next * 4) / 4;
		if (isGlobe) {
			globeZoom = clampZoom(stepped);
			settle = true;
		} else {
			flatZoom = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, stepped));
		}
	}

	/** Turns the globe to `target`: eased, or at once under reduced motion. Never blocks input. */
	function turnTo(target: Rotation) {
		const path = turnPath(rot, target);
		const still = target.every((v, i) => Math.abs(v - rot[i]) < 0.05);
		aim = target;
		settle = false;
		turner.turn(
			rot,
			target,
			still ? 0 : turnDuration(path.angle, motion.reduced),
			(next) => (rot = next),
			() => {
				aim = null;
				settle = true;
			}
		);
	}

	function centerOnPawn() {
		const loc = pawnCity();
		if (loc === undefined) return;
		if (isGlobe) {
			const city = cities[loc];
			turnTo(rotationFor(city.lon, city.lat));
			return;
		}
		if (!scroller) return;
		const p = layout.points[loc];
		const el = scroller;
		el.scrollTo({
			left: (p.x / W) * el.scrollWidth - el.clientWidth / 2,
			top: (p.y / H) * el.scrollHeight - el.clientHeight / 2
		});
	}

	// Dragging: the point under the finger stays under it. Capture starts only after a real move,
	// so a plain tap still reaches the city buttons.
	let drag: { id: number; last: Point; x: number; y: number; active: boolean } | null = null;
	let queued: Point | null = null;
	let frameId = 0;

	function svgPoint(e: PointerEvent): Point | null {
		const m = svgEl?.getScreenCTM();
		if (!m) return null;
		const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse());
		return { x: p.x, y: p.y };
	}

	function applyDrag() {
		frameId = 0;
		if (!drag?.active || !queued) return;
		rot = dragRotation(rot, drag.last, queued, globeSize, globeZoom);
		drag.last = queued;
		queued = null;
	}

	function dragDown(e: PointerEvent) {
		if (!isGlobe || !e.isPrimary || (e.pointerType === 'mouse' && e.button !== 0)) return;
		const at = svgPoint(e);
		if (!at) return;
		drag = { id: e.pointerId, last: at, x: e.clientX, y: e.clientY, active: false };
	}

	function dragMove(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.id) return;
		if (!drag.active) {
			if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 5) return;
			drag.active = true;
			turner.cancel();
			aim = null;
			settle = false;
			dragging = true;
			scroller?.setPointerCapture(e.pointerId);
		}
		lastDragAt = performance.now();
		queued = svgPoint(e);
		if (!frameId) frameId = requestAnimationFrame(applyDrag);
	}

	function dragEnd(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.id) return;
		const moved = drag.active;
		if (frameId) cancelAnimationFrame(frameId);
		applyDrag();
		drag = null;
		queued = null;
		dragging = false;
		if (!moved) return;
		lastDragAt = performance.now();
		const flat = leveled(rot);
		if (flat.some((v, i) => Math.abs(v - rot[i]) > 0.01)) turnTo(flat);
		else settle = true;
	}

	function stageKey(e: KeyboardEvent) {
		if (!isGlobe || e.target !== e.currentTarget || e.ctrlKey || e.metaKey || e.altKey) return;
		const step = e.shiftKey ? 30 : 10;
		const turns: Record<string, [number, number]> = {
			ArrowLeft: [-step, 0],
			ArrowRight: [step, 0],
			ArrowUp: [0, step],
			ArrowDown: [0, -step]
		};
		const turn = turns[e.key];
		if (turn) {
			e.preventDefault();
			turnTo(turnBy(aim ?? rot, turn[0], turn[1]));
		} else if (e.key === '+' || e.key === '=') {
			e.preventDefault();
			setZoom(globeZoom + 0.5);
		} else if (e.key === '-' || e.key === '_') {
			e.preventDefault();
			setZoom(globeZoom - 0.5);
		} else if (e.key === 'Home') {
			e.preventDefault();
			centerOnPawn();
		}
	}

	// On the globe the camera follows the action: a new effect on the far side turns the globe to it,
	// unless the player has just been steering it by hand.
	const framed = new WeakSet<object>();
	$effect(() => {
		const active = fx.active;
		if (!isGlobe) return;
		untrack(() => {
			const fresh = active.find((c) => !framed.has(c) && cueCities(c) !== null);
			for (const c of active) framed.add(c);
			const ids = fresh ? cueCities(fresh) : null;
			if (!ids || drag || performance.now() - lastDragAt < 3000) return;
			const a = cities[ids[0]];
			const b = cities[ids[ids.length - 1]];
			const [lon, lat] =
				ids.length === 2 ? framingPoint([a.lon, a.lat], [b.lon, b.lat]) : ([a.lon, a.lat] as [number, number]);
			const target = turnTarget(aim ?? rot, lon, lat);
			if (target) turnTo(target);
		});
	});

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
			const next = nextCity(layout.points, id, dir, pickIds);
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

	function segKey(e: KeyboardEvent) {
		const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
		if (!step) return;
		e.preventDefault();
		const count = PROJECTION_IDS.length;
		const next = PROJECTION_IDS[(PROJECTION_IDS.indexOf(mode) + step + count) % count];
		projection.set(next);
		(e.currentTarget as HTMLElement).querySelector<HTMLElement>(`[data-projection-option="${next}"]`)?.focus();
	}

	function cubeSlots(id: CityId, ci: number) {
		return cubeOffsets(ci, shownCubes(holds, view, id, ci));
	}

	function crowded(id: CityId): boolean {
		return COLORS.some((_, ci) => shownCubes(holds, view, id, ci) >= 3);
	}
</script>

<div class="wrap">
	{#if fx.rewind > 0 && !motion.reduced}
		{#key fx.rewind}<span class="rewind" aria-hidden="true"></span>{/key}
	{/if}
	<div class="tools">
		<!-- svelte-ignore a11y_interactive_supports_focus -->
		<div
			class="seg"
			role="radiogroup"
			aria-label="Map projection"
			onkeydown={segKey}
		>
			{#each PROJECTION_IDS as id (id)}
				<button
					type="button"
					role="radio"
					class="seg-btn"
					class:on={mode === id}
					aria-checked={mode === id}
					tabindex={mode === id ? 0 : -1}
					data-projection-option={id}
					onclick={() => projection.set(id)}
				>{PROJECTION_LABELS[id]}</button>
			{/each}
		</div>
		<div class="zoomers">
			<button type="button" class="btn small" onclick={() => setZoom(zoom - 0.5)} disabled={zoom <= ZOOM_MIN} aria-label="Zoom out">−</button>
			<button type="button" class="btn small" onclick={() => setZoom(zoom + 0.5)} disabled={zoom >= ZOOM_MAX} aria-label="Zoom in">+</button>
			<button type="button" class="btn small" onclick={centerOnPawn}>Find pawn</button>
		</div>
		<div class="caption">
			<span class="muted hint" id="{uid}-hint">
				{#if isGlobe}
					Drag to rotate, arrow keys turn the globe, +/- zoom.
				{:else}
					Dashed purple lines wrap around the map edges.
				{/if}
			</span>
			<FxSkip />
		</div>
	</div>
	{#if isGlobe}
		<p class="far-note muted" role="status">
			{#if farCount > 0}
				{farCount} highlighted {farCount === 1 ? 'city is' : 'cities are'} on the far side: rotate, or use the list.
			{/if}
		</p>
	{/if}
	<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
	<div
		class="stage"
		class:dragging
		data-projection={mode}
		data-rotation={isGlobe ? `${round1(center[0])},${round1(center[1])}` : undefined}
		data-zoom={isGlobe ? globeZoom : undefined}
		role={isGlobe ? 'application' : 'presentation'}
		aria-label={isGlobe ? 'Rotatable globe of the 48 cities' : undefined}
		aria-describedby={isGlobe ? `${uid}-hint` : undefined}
		tabindex={isGlobe ? 0 : undefined}
		bind:clientWidth={stageWidth}
		onpointerdowncapture={() => fx.busy && fx.skip()}
		onkeydown={stageKey}
	>
		<div
			class="scroller"
			class:lost
			role="presentation"
			bind:this={scroller}
			onpointerdown={dragDown}
			onpointermove={dragMove}
			onpointerup={dragEnd}
			onpointercancel={dragEnd}
		>
			<svg
				bind:this={svgEl}
				viewBox="0 0 {W} {H}"
				role="group"
				aria-label="World map of 48 cities"
				style:width={isGlobe ? '100%' : `${zoom * 100}%`}
				style:min-width={isGlobe ? undefined : `${zoom * 1000}px`}
			>
				<MapDefs {landPath} outlinePath={outline} globe={globeInfo} />

				{#if globeInfo}
					<circle class="atmosphere" cx={globeInfo.cx} cy={globeInfo.cy} r={globeInfo.radius * 1.1} fill="url(#fxm-globe-atmo)" aria-hidden="true" />
					<circle cx={globeInfo.cx} cy={globeInfo.cy} r={globeInfo.radius} fill="url(#fxm-globe-sea)" aria-hidden="true" />
				{:else if outline}
					<path d={outline} fill="url(#fxm-sea)" aria-hidden="true" />
					<path d={outline} fill="url(#fxm-sea-glow)" aria-hidden="true" />
				{:else}
					<rect width={W} height={H} fill="url(#fxm-sea)" aria-hidden="true" />
					<rect width={W} height={H} fill="url(#fxm-sea-glow)" aria-hidden="true" />
				{/if}

				<path d={gridPath} class="grid" aria-hidden="true" />

				<g aria-hidden="true">
					<use href="#fxm-land-shape" class="land-halo" />
					<use href="#fxm-land-shape" fill="url(#fxm-land)" />
					<use href="#fxm-land-shape" class="land-rim" clip-path="url(#fxm-land-clip)" />
					<use href="#fxm-land-shape" class="land-coast" />
				</g>

				{#if globeInfo}
					<circle cx={globeInfo.cx} cy={globeInfo.cy} r={globeInfo.radius} fill="url(#fxm-globe-limb)" pointer-events="none" aria-hidden="true" />
					<circle
						cx={globeInfo.cx - globeInfo.radius * 0.36}
						cy={globeInfo.cy - globeInfo.radius * 0.42}
						r={globeInfo.radius * 0.6}
						fill="url(#fxm-globe-spec)"
						clip-path="url(#fxm-sphere-clip)"
						pointer-events="none"
						aria-hidden="true"
					/>
					<circle class="rim" cx={globeInfo.cx} cy={globeInfo.cy} r={globeInfo.radius} aria-hidden="true" />
				{:else if outline}
					<path d={outline} class="rim" aria-hidden="true" />
				{/if}

				<g aria-hidden="true" pointer-events="none">
					{#each cities as city (city.id)}
						{@const p = layout.points[city.id]}
						{#if layout.visible[city.id]}
							<circle cx={p.x} cy={p.y} r="46" fill="url(#fxm-glow-{city.color.toLowerCase()})" opacity={layout.fade[city.id]} />
						{/if}
					{/each}
				</g>

				<g class="routes" aria-hidden="true">
					{#each layout.edges as e (`${e.a}-${e.b}`)}
						{@const lit = hover !== null && (e.a === hover || e.b === hover)}
						{#if e.path !== undefined}
							<path d={e.path} class="route" class:lit />
						{:else}
							{#each e.curves as q, i (i)}
								<path d={quadPath(q)} class="route" class:wrap={e.wrap} class:lit />
							{/each}
						{/if}
					{/each}
				</g>

				{#if !globeInfo}
					{#if outline}
						<rect width={W} height={H} fill="url(#fxm-vignette)" clip-path="url(#fxm-sphere-clip)" pointer-events="none" aria-hidden="true" />
					{:else}
						<rect width={W} height={H} fill="url(#fxm-vignette)" pointer-events="none" aria-hidden="true" />
					{/if}
				{/if}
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
						style:display={layout.visible[city.id] ? null : 'none'}
						opacity={layout.fade[city.id]}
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
						{#if neighbors.has(city.id)}
							<circle r="17" class="neighbor" />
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
						<text x={l.x} y={l.y} text-anchor={l.anchor} font-size={l.font} opacity={layout.fade[city.id]} class="name" class:here={truePawnsAt.has(city.id)}>{city.name}</text>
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
						<g style:display={layout.visible[id] ? null : 'none'} opacity={layout.fade[id]}>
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
						</g>
					{/each}
				</g>

				<FxLayer {cities} {layout} {view} edges={edgeIndex} />

				{#each pickIds as id (id)}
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
						onclick={() => performance.now() - lastDragAt > 250 && onpick?.(id)}
						onkeydown={(e) => pickKey(e, id)}
						onfocus={() => (hover = id)}
						onblur={() => (hover = hover === id ? null : hover)}
						onpointerenter={() => (hover = id)}
						onpointerleave={() => (hover = hover === id ? null : hover)}
					/>
					{@const costs = pickCosts(id)}
					{#each costs.slice(0, 3) as c, i (c)}
						<rect
							class="pick-cost"
							x={p.x + 12 + i * 7}
							y={p.y - 26 + i * 2}
							width="11"
							height="15"
							rx="2"
							fill={DISEASES[cities[c].color].cssVar}
							data-cost={c}
						/>
					{/each}
					{#if costs.length > 3}
						<text class="pick-more" x={p.x + 12 + 3 * 7 + 3} y={p.y - 14}>+</text>
					{/if}
				{/each}
			</svg>
		</div>
		<FxOverlay outbreaks={holds.outbreaks} />
	</div>
</div>

<style>
	.wrap {
		position: relative;
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
	}

	.rewind {
		position: absolute;
		inset: 0;
		z-index: 5;
		pointer-events: none;
		border-radius: var(--radius);
		box-shadow: inset 0 0 0 2px color-mix(in srgb, var(--warn) 70%, transparent);
		animation: rewind-cue 0.5s ease-out forwards;
	}

	@keyframes rewind-cue {
		from {
			opacity: 1;
		}
		to {
			opacity: 0;
		}
	}

	.tools {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		flex-wrap: wrap;
	}

	.hint {
		flex: 1 1 auto;
		min-width: 0;
		font-size: 0.78rem;
	}

	.zoomers {
		display: inline-flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.caption {
		display: flex;
		flex: 1 1 18rem;
		align-items: center;
		gap: 0.5rem;
		min-width: 0;
	}

	.seg {
		display: inline-flex;
		max-width: 100%;
		overflow-x: auto;
		scrollbar-width: none;
		padding: 2px;
		gap: 2px;
		border-radius: 999px;
		border: 1px solid var(--border);
		background: var(--bg-elev, var(--panel));
	}

	.seg-btn {
		font: inherit;
		font-size: 0.78rem;
		font-weight: 600;
		line-height: 1;
		padding: 0.42rem 0.7rem;
		border-radius: 999px;
		border: 0;
		background: transparent;
		color: var(--muted);
		cursor: pointer;
		white-space: nowrap;
		flex: none;
		transition:
			background 0.15s,
			color 0.15s;
	}

	@media (pointer: coarse) {
		.seg-btn {
			min-height: 2.5rem;
			padding-inline: 0.85rem;
			font-size: 0.85rem;
		}
	}

	@media (pointer: coarse) and (max-width: 379px) {
		.seg-btn {
			padding-inline: 0.55rem;
		}
	}

	.seg-btn:hover {
		color: var(--fg);
	}

	.seg-btn.on {
		background: var(--accent);
		color: var(--accent-ink, #1d1700);
	}

	.seg-btn:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	.far-note {
		margin: 0;
		min-height: 1.2em;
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
		--fx-globe-a: #1d4f7c;
		--fx-globe-b: #071320;
		--fx-limb: #010409;
		--fx-atmo: #5aa8ff;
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

	/* Maps that draw their own outline sit on the panel, not on sea. */
	.stage[data-projection='equal-earth'],
	.stage[data-projection='globe'] {
		background: var(--panel);
	}

	.stage[data-projection='globe'] {
		touch-action: none;
		cursor: grab;
	}

	.stage[data-projection='globe'].dragging {
		cursor: grabbing;
	}

	/* The globe swallows every touch drag, so leave a strip at each side that still scrolls the page. */
	@media (pointer: coarse) {
		.stage[data-projection='globe'] {
			margin-inline: 1rem;
		}
	}

	.stage:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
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
		--fx-globe-a: #e4f1f6;
		--fx-globe-b: #9fc0cf;
		--fx-limb: #3d5666;
		--fx-atmo: #7fb8e6;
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

	.stage[data-projection='globe'] .scroller {
		overflow: hidden;
		max-height: none;
	}

	.stage[data-projection='globe'] svg {
		max-height: min(72vh, 700px);
	}

	.scroller.lost {
		filter: saturate(0.45) brightness(0.86);
	}

	svg {
		display: block;
		height: auto;
	}

	.grid {
		fill: none;
		stroke: var(--fx-grid);
		stroke-width: 1;
		stroke-dasharray: 2 7;
	}

	.rim {
		fill: none;
		stroke: var(--fx-coast-glow);
		stroke-width: 2;
		opacity: 0.55;
		pointer-events: none;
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

	.neighbor {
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

	.pick-cost {
		stroke: #fff;
		stroke-width: 1.5;
		pointer-events: none;
		filter: drop-shadow(0 1px 1.5px rgb(0 0 0 / 0.55));
	}

	.pick-more {
		fill: #fff;
		font-size: 14px;
		font-weight: 700;
		pointer-events: none;
		paint-order: stroke;
		stroke: rgb(0 0 0 / 0.6);
		stroke-width: 3;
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
