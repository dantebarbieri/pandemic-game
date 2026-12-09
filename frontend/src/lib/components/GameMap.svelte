<script lang="ts">
	import { DISEASES, ROLE_INFO, markerPath } from '#lib/game/info.ts';
	import { cubeOffsets, layoutMap, pawnOffsets, project } from '#lib/game/map.ts';
	import type { Highlight } from '#lib/game/log.ts';
	import { seatName } from '#lib/play/seating.ts';
	import { COLORS } from '#lib/play/types.ts';
	import type { CityId, MapCity, PlayerId, PlayerView } from '#lib/play/types.ts';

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
	}

	let {
		cities,
		view,
		names,
		selectable = new Set<CityId>(),
		pickLabel = (id) => cities[id]?.name ?? '',
		onpick,
		highlights = new Map<CityId, Highlight>(),
		emphasis = null
	}: Props = $props();

	const layout = $derived(layoutMap(cities));
	const W = $derived(layout.width);
	const H = $derived(layout.height);

	const lons = [-120, -90, -60, -30, 0, 30, 60, 90, 120, 150];
	const lats = [60, 30, 0, -30];
	const grid = $derived({
		v: lons.map((l) => project(0, l).x),
		h: lats.map((l) => project(l, 0).y)
	});

	const pawnsAt = $derived.by(() => {
		const map = new Map<CityId, PlayerId[]>();
		view.players.forEach((p, seat) => {
			const list = map.get(p.location);
			if (list) list.push(seat);
			else map.set(p.location, [seat]);
		});
		return map;
	});

	const selectableList = $derived([...selectable]);

	let zoom = $state(1);
	let scroller = $state<HTMLDivElement>();

	function setZoom(next: number) {
		zoom = Math.min(3, Math.max(1, Math.round(next * 4) / 4));
	}

	function centerOnPawn() {
		const seat = view.viewer ?? view.turn;
		const loc = view.players[seat]?.location;
		if (loc === undefined || !scroller) return;
		const p = layout.points[loc];
		const el = scroller;
		const fx = p.x / W;
		const fy = p.y / H;
		el.scrollTo({
			left: fx * el.scrollWidth - el.clientWidth / 2,
			top: fy * el.scrollHeight - el.clientHeight / 2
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
		const here = pawnsAt.get(id);
		if (here?.length) {
			parts.push(
				`pawns: ${here.map((s) => `${seatName(names, s)} (${ROLE_INFO[view.players[s].role].name})`).join(', ')}`
			);
		}
		return parts.join('; ');
	}

	function ringClass(id: CityId): string | null {
		return highlights.get(id) ?? null;
	}

	function activate(e: KeyboardEvent, id: CityId) {
		if (e.key === 'Enter' || e.key === ' ') {
			e.preventDefault();
			onpick?.(id);
		}
	}
</script>

<div class="wrap">
	<div class="tools">
		<button type="button" class="btn small" onclick={() => setZoom(zoom - 0.5)} disabled={zoom <= 1} aria-label="Zoom out">−</button>
		<button type="button" class="btn small" onclick={() => setZoom(zoom + 0.5)} disabled={zoom >= 3} aria-label="Zoom in">+</button>
		<button type="button" class="btn small" onclick={centerOnPawn}>Find pawn</button>
		<span class="muted hint">Dashed purple lines wrap around the map edges.</span>
	</div>
	<div class="scroller" bind:this={scroller}>
		<svg
			viewBox="0 0 {W} {H}"
			role="group"
			aria-label="World map of 48 cities"
			style:width="{zoom * 100}%"
			style:min-width="{zoom * 880}px"
		>
			<rect width={W} height={H} rx="14" fill="var(--sea)" />
			{#each grid.v as x (x)}
				<line x1={x} y1="0" x2={x} y2={H} stroke="var(--land-line)" stroke-width="1" />
			{/each}
			{#each grid.h as y (y)}
				<line x1="0" y1={y} x2={W} y2={y} stroke="var(--land-line)" stroke-width="1" />
			{/each}

			{#each cities as city (city.id)}
				<circle
					cx={layout.points[city.id].x}
					cy={layout.points[city.id].y}
					r="34"
					fill={DISEASES[city.color].cssVar}
					opacity="0.09"
				/>
			{/each}

			{#each layout.edges as e (`${e.a}-${e.b}`)}
				{#each e.segments as seg, i (i)}
					<line
						x1={seg[0].x}
						y1={seg[0].y}
						x2={seg[1].x}
						y2={seg[1].y}
						stroke={e.wrap ? 'var(--edge-wrap)' : 'var(--edge)'}
						stroke-width={e.wrap ? 2 : 1.6}
						stroke-dasharray={e.wrap ? '7 5' : undefined}
						opacity="0.85"
					/>
				{/each}
			{/each}

			{#each cities as city (city.id)}
				{@const p = layout.points[city.id]}
				{@const state = view.cities[city.id]}
				{@const label = layout.labels[city.id]}
				{@const ring = ringClass(city.id)}
				{@const here = pawnsAt.get(city.id) ?? []}
				{@const offsets = pawnOffsets(here.length)}
				<g transform="translate({p.x} {p.y})" role="img" aria-label={describe(city.id)}>
					{#if ring}
						<circle r="25" class="ring {ring}" />
					{/if}
					{#if emphasis === city.id}
						<circle r="29" class="ring emphasis" />
					{/if}
					<path
						d={markerPath(DISEASES[city.color].shape, 0, 0, 10.5)}
						fill={DISEASES[city.color].cssVar}
						stroke="var(--cube-stroke)"
						stroke-width="1.6"
					/>
					{#if state.station}
						<path d="M-6 1 L0 -6 L6 1 V6 H-6 Z" fill="#ffffff" stroke="#10141b" stroke-width="1.2" stroke-linejoin="round" />
					{:else}
						<text y="3.6" text-anchor="middle" class="letter" fill={DISEASES[city.color].ink}>{DISEASES[city.color].letter}</text>
					{/if}

					{#each COLORS as color, ci (color)}
						{#each cubeOffsets(ci, state.cubes[ci], 16.5) as o, k (k)}
							<path
								d={markerPath(DISEASES[color].shape, o.x, o.y, 3.9)}
								fill={DISEASES[color].cssVar}
								stroke="var(--cube-stroke)"
								stroke-width="1"
							/>
						{/each}
					{/each}

					{#each here as seat, i (seat)}
						{@const role = ROLE_INFO[view.players[seat].role]}
						<g transform="translate({offsets[i].x} {offsets[i].y})">
							<circle
								r="9"
								fill={role.fill}
								stroke={seat === view.viewer ? 'var(--accent)' : '#10141b'}
								stroke-width={seat === view.viewer ? 2.6 : 1.4}
							/>
							<text y="3.8" text-anchor="middle" class="seat" fill={role.text}>{seat + 1}</text>
						</g>
					{/each}
				</g>
				<text
					x={label.x}
					y={label.y}
					text-anchor={label.anchor}
					class="name"
					class:here={here.length > 0}
					aria-hidden="true">{city.name}</text
				>
			{/each}

			{#each selectableList as id (id)}
				{@const p = layout.points[id]}
				<circle
					cx={p.x}
					cy={p.y}
					r="22"
					class="pick"
					role="button"
					tabindex="0"
					aria-label={pickLabel(id)}
					onclick={() => onpick?.(id)}
					onkeydown={(e) => activate(e, id)}
				/>
			{/each}
		</svg>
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

	.scroller {
		overflow: auto;
		border: 1px solid var(--border);
		border-radius: 14px;
		max-height: 75vh;
		background: var(--sea);
	}

	svg {
		display: block;
		height: auto;
	}

	.letter {
		font-size: 10px;
		font-weight: 800;
		pointer-events: none;
	}

	.seat {
		font-size: 11px;
		font-weight: 800;
		pointer-events: none;
	}

	.name {
		font-size: 14px;
		fill: var(--fg);
		stroke: var(--sea);
		stroke-width: 3.5px;
		paint-order: stroke;
		stroke-linejoin: round;
		pointer-events: none;
	}

	.name.here {
		font-weight: 700;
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

	.pick {
		fill: color-mix(in srgb, var(--accent) 18%, transparent);
		stroke: var(--accent);
		stroke-width: 3;
		stroke-dasharray: 6 4;
		cursor: pointer;
	}

	.pick:hover,
	.pick:focus-visible {
		fill: color-mix(in srgb, var(--accent) 38%, transparent);
		outline: none;
		stroke-width: 4.5;
	}
</style>
