// Map geometry shared by every projection: relaxation that keeps dots from overlapping, curved
// (and wrap-around) routes on the flat maps, greedy label placement and the small layouts for
// pawns and cube piles. The projections themselves live in `#lib/map/`.

import type { CityId, MapCity } from '#lib/play/types.ts';
import { CLASSIC_FRAME, flatFrame, type FlatFrame, type FlatProjectionId } from '#lib/map/flat.ts';
import type { Bounds, EdgeLine, LabelBox, MapLayout, Point, Quad } from '#lib/map/types.ts';

export { LAT_MAX, LAT_MIN, LON_MAX, LON_MIN, MAP_HEIGHT, MAP_WIDTH, PAD, PPD } from '#lib/map/flat.ts';
export type { Bounds, EdgeLine, LabelBox, MapLayout, PathSample, Point, Quad } from '#lib/map/types.ts';

/** Minimum centre-to-centre distance after relaxation. */
export const MIN_SEPARATION = 36;

/** The classic map's pixel mapping, kept for callers that only need that one. */
export function project(lat: number, lon: number): Point {
	return CLASSIC_FRAME.project(lat, lon);
}

export interface RelaxOptions {
	minDistance?: number;
	iterations?: number;
	/** The area points are kept inside; the classic frame's by default. */
	bounds?: Bounds;
	/** Inactive points stay where they start and push nothing. */
	active?: readonly boolean[];
	/** Where to begin instead of the origins, to carry a previous result over to a new frame. */
	start?: readonly Point[];
}

/** Pull overlapping points apart while a weak spring keeps them near their true position. */
export function relax(origins: readonly Point[], options: RelaxOptions = {}): Point[] {
	const { minDistance = MIN_SEPARATION, iterations = 120, bounds = CLASSIC_FRAME.bounds, active, start } = options;
	const pts = origins.map((p, i) => ({ ...(start?.[i] ?? p) }));
	const live = pts.map((_, i) => active?.[i] !== false);
	for (let it = 0; it < iterations; it++) {
		for (let i = 0; i < pts.length; i++) {
			if (!live[i]) continue;
			for (let j = i + 1; j < pts.length; j++) {
				if (!live[j]) continue;
				let dx = pts[j].x - pts[i].x;
				let dy = pts[j].y - pts[i].y;
				let d = Math.hypot(dx, dy);
				if (d >= minDistance) continue;
				if (d < 0.001) {
					dx = 1;
					dy = 0;
					d = 1;
				}
				const push = (minDistance - d) / 2;
				const ux = dx / d;
				const uy = dy / d;
				pts[i].x -= ux * push;
				pts[i].y -= uy * push;
				pts[j].x += ux * push;
				pts[j].y += uy * push;
			}
		}
		for (let i = 0; i < pts.length; i++) {
			if (!live[i]) continue;
			pts[i].x += (origins[i].x - pts[i].x) * 0.04;
			pts[i].y += (origins[i].y - pts[i].y) * 0.04;
			pts[i].x = Math.min(bounds.maxX, Math.max(bounds.minX, pts[i].x));
			pts[i].y = Math.min(bounds.maxY, Math.max(bounds.minY, pts[i].y));
		}
	}
	return pts;
}

/** Whether the shortest connection between two cities goes around the back of the map. */
export function isWrapEdge(a: MapCity, b: MapCity): boolean {
	return Math.abs(a.lon - b.lon) > 180;
}

/**
 * A gentle arc between two points, bowing towards the top of the map whatever the direction of
 * travel, so a route and its reverse look the same.
 */
export function bendCurve(a: Point, b: Point, ratio = 0.12, cap = 22): Quad {
	const dx = b.x - a.x;
	const dy = b.y - a.y;
	const len = Math.hypot(dx, dy) || 1;
	let nx = dy / len;
	let ny = -dx / len;
	if (ny > 0 || (ny === 0 && nx < 0)) {
		nx = -nx;
		ny = -ny;
	}
	const bend = Math.min(cap, len * ratio);
	return { a, b, c: { x: (a.x + b.x) / 2 + nx * bend, y: (a.y + b.y) / 2 + ny * bend } };
}

export function buildEdges(cities: readonly MapCity[], points: readonly Point[], frame: FlatFrame = CLASSIC_FRAME): EdgeLine[] {
	const edges: EdgeLine[] = [];
	for (const city of cities) {
		for (const other of city.adjacent) {
			if (other < city.id) continue;
			const a = cities[city.id];
			const b = cities[other];
			const pa = points[a.id];
			const pb = points[b.id];
			if (!isWrapEdge(a, b)) {
				edges.push({ a: a.id, b: b.id, wrap: false, segments: [[pa, pb]], curves: [bendCurve(pa, pb)] });
				continue;
			}
			const [east, west] = a.lon > b.lon ? [a, b] : [b, a];
			const pe = points[east.id];
			const pw = points[west.id];
			const ends = frame.wrapEnds(east, west, pe, pw);
			const out: [Point, Point] = [pe, ends.right];
			const back: [Point, Point] = [ends.left, pw];
			edges.push({
				a: a.id,
				b: b.id,
				wrap: true,
				segments: [out, back],
				curves: [bendCurve(...out, 0.1, 16), bendCurve(...back, 0.1, 16)]
			});
		}
	}
	return edges;
}

const LABEL_FONT = 17;
const CHAR_WIDTH = 0.53;

interface Rect {
	left: number;
	top: number;
	width: number;
	height: number;
}

function overlaps(a: Rect, b: Rect): boolean {
	return !(
		a.left + a.width <= b.left ||
		b.left + b.width <= a.left ||
		a.top + a.height <= b.top ||
		b.top + b.height <= a.top
	);
}

/** Map-unit font size of the labels at a zoom level: they shrink a little as the map grows. */
export function labelFont(zoom: number): number {
	return LABEL_FONT / Math.pow(Math.max(1, zoom), 0.6);
}

export interface LabelOptions {
	/** The frame the labels must stay inside; the classic frame's width by default. */
	width?: number;
	height?: number;
	dotRadius?: number;
	zoom?: number;
	/** Cities that are not visible get no label and do not block others. */
	visible?: readonly boolean[];
}

/**
 * Greedy label placement: below the dot, then above the pawns, then beside the cube piles. A label
 * that finds no free spot keeps its first position and is flagged `clash` so it can be shown only
 * when it matters.
 */
export function placeLabels(cities: readonly MapCity[], points: readonly Point[], options: LabelOptions = {}): LabelBox[] {
	const { width = CLASSIC_FRAME.width, height = Infinity, dotRadius = 17, zoom = 1, visible } = options;
	const font = labelFont(zoom);
	const placed: LabelBox[] = [];
	const result: LabelBox[] = new Array<LabelBox>(cities.length);
	const shown = (id: number) => visible?.[id] !== false;
	const dots = points.map((p, id) =>
		shown(id)
			? { left: p.x - dotRadius, top: p.y - dotRadius, width: dotRadius * 2, height: dotRadius * 2 }
			: { left: -1e9, top: -1e9, width: 0, height: 0 }
	);
	const order = cities
		.map((c) => c.id)
		.filter(shown)
		.sort((a, b) => points[a].y - points[b].y || points[a].x - points[b].x);
	for (const id of order) {
		const p = points[id];
		const w = cities[id].name.length * CHAR_WIDTH * font + 4;
		const h = font + 3;
		const below = 19;
		const above = 44;
		const side = 36;
		const candidates = [
			{ x: p.x, y: p.y + below + font - 1, anchor: 'middle', left: p.x - w / 2, top: p.y + below, width: w, height: h },
			{ x: p.x, y: p.y - above - 2, anchor: 'middle', left: p.x - w / 2, top: p.y - above - h, width: w, height: h },
			{ x: p.x + side, y: p.y + font * 0.35, anchor: 'start', left: p.x + side, top: p.y - h / 2, width: w, height: h },
			{ x: p.x - side, y: p.y + font * 0.35, anchor: 'end', left: p.x - side - w, top: p.y - h / 2, width: w, height: h }
		] as const;
		const fits = (c: (typeof candidates)[number]) =>
			c.left >= 0 &&
			c.left + c.width <= width &&
			c.top >= 0 &&
			c.top + c.height <= height &&
			!placed.some((q) => overlaps(c, q)) &&
			!dots.some((d, i) => i !== id && overlaps(c, d));
		const free = candidates.find(fits);
		const pick = free ?? candidates[0];
		const box: LabelBox = { ...pick, font, clash: free === undefined };
		placed.push(box);
		result[id] = box;
	}
	for (const c of cities) {
		if (shown(c.id)) continue;
		const p = points[c.id];
		result[c.id] = { x: p.x, y: p.y, anchor: 'middle', font, clash: true, hidden: true, left: p.x, top: p.y, width: 0, height: 0 };
	}
	return result;
}

const flatLayouts = new WeakMap<readonly MapCity[], Map<FlatProjectionId, MapLayout>>();

/** The layout of the cities on one of the flat maps; the same object comes back for the same input. */
export function layoutMap(cities: readonly MapCity[], id: FlatProjectionId = 'classic'): MapLayout {
	let byId = flatLayouts.get(cities);
	if (!byId) flatLayouts.set(cities, (byId = new Map()));
	const known = byId.get(id);
	if (known) return known;
	const frame = flatFrame(id);
	const origins = cities.map((c) => frame.project(c.lat, c.lon));
	const points = relax(origins, { bounds: frame.bounds });
	const layout: MapLayout = {
		kind: id,
		width: frame.width,
		height: frame.height,
		points,
		origins,
		visible: cities.map(() => true),
		fade: cities.map(() => 1),
		edges: buildEdges(cities, points, frame),
		labels: placeLabels(cities, points, { width: frame.width, height: frame.height }),
		deck: { x: 96, y: frame.height - 86 }
	};
	byId.set(id, layout);
	return layout;
}

/**
 * Pawn positions above a city dot: one row, or two staggered rows once more than four share a
 * city. Always symmetric around the dot and above its centre.
 */
export function pawnOffsets(count: number, radius = 27): Point[] {
	if (count <= 0) return [];
	const spacing = 17;
	const rowSize = count <= 4 ? count : Math.ceil(count / 2);
	return Array.from({ length: count }, (_, i) => {
		const row = i < rowSize ? 0 : 1;
		const inRow = row === 0 ? rowSize : count - rowSize;
		const k = row === 0 ? i : i - rowSize;
		const x = (k - (inRow - 1) / 2) * spacing;
		return { x, y: -radius - row * 10 + Math.abs(x) * 0.1 };
	});
}

/** Centre of the cube pile of a colour, relative to its city dot. */
const PILE_ANCHORS: readonly Point[] = [
	{ x: -30, y: 5 },
	{ x: 30, y: 5 },
	{ x: -30, y: -15 },
	{ x: 30, y: -15 }
];

/** Cube offsets within a pile: two on the bottom row, one on top. Independent of the count. */
const PILE_SLOTS: readonly Point[] = [
	{ x: -6.2, y: 0 },
	{ x: 6.2, y: 0 },
	{ x: 0, y: -10.2 }
];

/** Positions of the (up to three) cubes of one colour around a city dot. */
export function cubeOffsets(colorIndex: number, count: number, spread = 1): Point[] {
	const anchor = PILE_ANCHORS[colorIndex % PILE_ANCHORS.length];
	return PILE_SLOTS.slice(0, Math.max(0, Math.min(count, 3))).map((s) => ({
		x: anchor.x * spread + s.x,
		y: anchor.y * spread + s.y
	}));
}

export type Direction = 'left' | 'right' | 'up' | 'down';

/**
 * The city to move to when an arrow key is pressed: the nearest one roughly in that direction,
 * optionally limited to `among` (for example the cities that can be picked).
 */
export function nextCity(
	points: readonly Point[],
	from: CityId,
	dir: Direction,
	among?: Iterable<CityId>
): CityId | null {
	const v = { left: [-1, 0], right: [1, 0], up: [0, -1], down: [0, 1] }[dir];
	const origin = points[from];
	let best: CityId | null = null;
	let bestScore = Infinity;
	for (const id of among ?? points.keys()) {
		if (id === from) continue;
		const dx = points[id].x - origin.x;
		const dy = points[id].y - origin.y;
		const along = dx * v[0] + dy * v[1];
		const across = Math.abs(dx * v[1] - dy * v[0]);
		if (along <= 1 || across > along * 1.7) continue;
		const score = along + across * 1.6;
		if (score < bestScore) {
			bestScore = score;
			best = id;
		}
	}
	return best;
}
