// Map geometry: an equirectangular projection of the cities' lat/lon, a small relaxation pass
// that keeps dots from overlapping, curved (and wrap-around) routes, greedy label placement and
// the small layouts for pawns and cube piles.

import type { CityId, MapCity } from '#lib/play/types.ts';

export const LON_MIN = -135;
export const LON_MAX = 165;
export const LAT_MAX = 66;
export const LAT_MIN = -42;
export const PAD = 34;
export const PPD = 5.2;

export const MAP_WIDTH = Math.round((LON_MAX - LON_MIN) * PPD + PAD * 2);
export const MAP_HEIGHT = Math.round((LAT_MAX - LAT_MIN) * PPD + PAD * 2);

/** Minimum centre-to-centre distance after relaxation. */
export const MIN_SEPARATION = 36;

export interface Point {
	x: number;
	y: number;
}

/** A quadratic Bézier: endpoints `a` and `b`, control point `c`. */
export interface Quad {
	a: Point;
	c: Point;
	b: Point;
}

export interface EdgeLine {
	a: CityId;
	b: CityId;
	/** True when the edge leaves one side of the map and re-enters on the other. */
	wrap: boolean;
	/** One segment, or two for a wrapping edge (east part first, then west part). */
	segments: [Point, Point][];
	/** The drawn route: one gentle curve per segment. */
	curves: Quad[];
}

export interface LabelBox {
	x: number;
	y: number;
	anchor: 'start' | 'middle' | 'end';
	/** Font size in map units. */
	font: number;
	/** True when this label overlaps another label or a city dot at its best position. */
	clash: boolean;
	/** Bounding box used for collision checks. */
	left: number;
	top: number;
	width: number;
	height: number;
}

export interface MapLayout {
	width: number;
	height: number;
	points: Point[];
	edges: EdgeLine[];
	labels: LabelBox[];
}

export function project(lat: number, lon: number): Point {
	return {
		x: PAD + (lon - LON_MIN) * PPD,
		y: PAD + (LAT_MAX - lat) * PPD
	};
}

/** Pull overlapping points apart while a weak spring keeps them near their true position. */
export function relax(origins: Point[], minDistance = MIN_SEPARATION, iterations = 120): Point[] {
	const pts = origins.map((p) => ({ ...p }));
	for (let it = 0; it < iterations; it++) {
		for (let i = 0; i < pts.length; i++) {
			for (let j = i + 1; j < pts.length; j++) {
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
			pts[i].x += (origins[i].x - pts[i].x) * 0.04;
			pts[i].y += (origins[i].y - pts[i].y) * 0.04;
			pts[i].x = Math.min(MAP_WIDTH - PAD / 2, Math.max(PAD / 2, pts[i].x));
			pts[i].y = Math.min(MAP_HEIGHT - PAD / 2, Math.max(PAD / 2, pts[i].y));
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

/** Where the straight line between two cities crosses the map edge when going around the back. */
export function wrapCrossing(east: Point, west: Point): number {
	const t = (MAP_WIDTH - east.x) / (west.x + 360 * PPD - east.x);
	return east.y + t * (west.y - east.y);
}

export function buildEdges(cities: MapCity[], points: Point[]): EdgeLine[] {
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
			const yEdge = wrapCrossing(pe, pw);
			const out: [Point, Point] = [pe, { x: MAP_WIDTH, y: yEdge }];
			const back: [Point, Point] = [{ x: 0, y: yEdge }, pw];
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

function overlaps(a: { left: number; top: number; width: number; height: number }, b: { left: number; top: number; width: number; height: number }): boolean {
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

/**
 * Greedy label placement: below the dot, then above the pawns, then beside the cube piles. A label
 * that finds no free spot keeps its first position and is flagged `clash` so it can be shown only
 * when it matters.
 */
export function placeLabels(cities: MapCity[], points: Point[], dotRadius = 17, zoom = 1): LabelBox[] {
	const font = labelFont(zoom);
	const placed: LabelBox[] = [];
	const result: LabelBox[] = new Array<LabelBox>(cities.length);
	const dots = points.map((p) => ({
		left: p.x - dotRadius,
		top: p.y - dotRadius,
		width: dotRadius * 2,
		height: dotRadius * 2
	}));
	const order = cities
		.map((c) => c.id)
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
			c.left + c.width <= MAP_WIDTH &&
			!placed.some((q) => overlaps(c, q)) &&
			!dots.some((d, i) => i !== id && overlaps(c, d));
		const free = candidates.find(fits);
		const pick = free ?? candidates[0];
		const box: LabelBox = { ...pick, font, clash: free === undefined };
		placed.push(box);
		result[id] = box;
	}
	return result;
}

export function layoutMap(cities: MapCity[]): MapLayout {
	const origins = cities.map((c) => project(c.lat, c.lon));
	const points = relax(origins);
	return {
		width: MAP_WIDTH,
		height: MAP_HEIGHT,
		points,
		edges: buildEdges(cities, points),
		labels: placeLabels(cities, points)
	};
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
