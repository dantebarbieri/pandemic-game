// Map geometry: an equirectangular projection of the cities' lat/lon, a small relaxation pass
// that keeps dots from overlapping, wrap-around edge segments and greedy label placement.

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

export interface EdgeLine {
	a: CityId;
	b: CityId;
	/** True when the edge leaves one side of the map and re-enters on the other. */
	wrap: boolean;
	/** One segment, or two for a wrapping edge (east part first, then west part). */
	segments: [Point, Point][];
}

export interface LabelBox {
	x: number;
	y: number;
	anchor: 'start' | 'middle' | 'end';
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
				edges.push({ a: a.id, b: b.id, wrap: false, segments: [[pa, pb]] });
				continue;
			}
			const [east, west] = a.lon > b.lon ? [a, b] : [b, a];
			const pe = points[east.id];
			const pw = points[west.id];
			const wrappedX = pw.x + 360 * PPD;
			const t = (MAP_WIDTH - pe.x) / (wrappedX - pe.x);
			const yEdge = pe.y + t * (pw.y - pe.y);
			edges.push({
				a: a.id,
				b: b.id,
				wrap: true,
				segments: [
					[pe, { x: MAP_WIDTH, y: yEdge }],
					[{ x: 0, y: yEdge }, pw]
				]
			});
		}
	}
	return edges;
}

const LABEL_FONT = 14;
const CHAR_WIDTH = 7.4;

function overlaps(a: LabelBox, b: { left: number; top: number; width: number; height: number }): boolean {
	return !(
		a.left + a.width <= b.left ||
		b.left + b.width <= a.left ||
		a.top + a.height <= b.top ||
		b.top + b.height <= a.top
	);
}

/** Greedy label placement: below, above, right, left of the dot, first spot without a clash. */
export function placeLabels(cities: MapCity[], points: Point[], dotRadius = 17): LabelBox[] {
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
		const w = cities[id].name.length * CHAR_WIDTH;
		const h = LABEL_FONT + 2;
		const gap = dotRadius + 3;
		const candidates: LabelBox[] = [
			{ x: p.x, y: p.y + gap + LABEL_FONT - 2, anchor: 'middle', left: p.x - w / 2, top: p.y + gap, width: w, height: h },
			{ x: p.x, y: p.y - gap - 2, anchor: 'middle', left: p.x - w / 2, top: p.y - gap - h, width: w, height: h },
			{ x: p.x + gap, y: p.y + 4, anchor: 'start', left: p.x + gap, top: p.y - h / 2, width: w, height: h },
			{ x: p.x - gap, y: p.y + 4, anchor: 'end', left: p.x - gap - w, top: p.y - h / 2, width: w, height: h }
		];
		const free = candidates.find(
			(c) =>
				c.left >= 0 &&
				c.left + c.width <= MAP_WIDTH &&
				!placed.some((q) => overlaps(c, q)) &&
				!dots.some((d, i) => i !== id && overlaps(c, d))
		);
		const choice = free ?? candidates[0];
		placed.push(choice);
		result[id] = choice;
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

/** Offsets that fan `count` pawns out over the upper half of a city dot. */
export function pawnOffsets(count: number, radius = 27): Point[] {
	return Array.from({ length: count }, (_, i) => {
		const angle = (-90 + (i - (count - 1) / 2) * 36) * (Math.PI / 180);
		return { x: Math.cos(angle) * radius, y: Math.sin(angle) * radius };
	});
}

/** Positions of the (up to three) cube pips of one color around a city dot. */
export function cubeOffsets(colorIndex: number, count: number, radius = 14): Point[] {
	const start = colorIndex * 90 + 17;
	return Array.from({ length: Math.min(count, 3) }, (_, i) => {
		const angle = (start + i * 28) * (Math.PI / 180);
		return { x: Math.cos(angle) * radius, y: Math.sin(angle) * radius };
	});
}
