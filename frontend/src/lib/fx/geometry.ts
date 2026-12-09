// Geometry for effects that follow the map's routes: pawn glides, outbreak pulses, card flights.

import { bendCurve, pawnOffsets, type EdgeLine, type MapLayout, type PathSample, type Point, type Quad } from '#lib/game/map.ts';
import { flatFrame } from '#lib/map/flat.ts';
import type { CityId, Color, MapCity, PlayerId } from '#lib/play/types.ts';

export type { PathSample } from '#lib/game/map.ts';

export function quadAt(q: Quad, t: number): Point {
	const u = 1 - t;
	return {
		x: u * u * q.a.x + 2 * u * t * q.c.x + t * t * q.b.x,
		y: u * u * q.a.y + 2 * u * t * q.c.y + t * t * q.b.y
	};
}

export function quadLength(q: Quad, steps = 12): number {
	let length = 0;
	let prev = q.a;
	for (let i = 1; i <= steps; i++) {
		const p = quadAt(q, i / steps);
		length += Math.hypot(p.x - prev.x, p.y - prev.y);
		prev = p;
	}
	return length;
}

export function reverseQuad(q: Quad): Quad {
	return { a: q.b, c: q.c, b: q.a };
}

const f = (n: number) => Math.round(n * 10) / 10;

export function quadPath(q: Quad): string {
	return `M${f(q.a.x)} ${f(q.a.y)}Q${f(q.c.x)} ${f(q.c.y)} ${f(q.b.x)} ${f(q.b.y)}`;
}

export function edgeKey(a: CityId, b: CityId): string {
	return a < b ? `${a}-${b}` : `${b}-${a}`;
}

export function indexEdges(edges: readonly EdgeLine[]): Map<string, EdgeLine> {
	return new Map(edges.map((e) => [edgeKey(e.a, e.b), e]));
}

/**
 * The curves to follow from `from` to `to` on a flat map: the drawn route between neighbouring
 * cities, otherwise a flight arc. Either one may leave one edge of the map and re-enter on the other.
 */
export function routeQuads(
	layout: Pick<MapLayout, 'points' | 'kind'>,
	cities: readonly MapCity[],
	edges: ReadonlyMap<string, EdgeLine>,
	from: CityId,
	to: CityId
): Quad[] {
	const pa = layout.points[from];
	const pb = layout.points[to];
	const wraps = Math.abs(cities[from].lon - cities[to].lon) > 180;
	const edge = cities[from].adjacent.includes(to) ? edges.get(edgeKey(from, to)) : undefined;

	if (edge) {
		// Edge curves run from the lower id to the higher one (east part first when wrapping).
		const eastFirst = !edge.wrap || cities[edge.a].lon > cities[edge.b].lon;
		const forward = from === edge.a;
		const ordered = edge.wrap && !eastFirst ? [...edge.curves].reverse().map(reverseQuad) : [...edge.curves];
		return forward ? ordered : [...ordered].reverse().map(reverseQuad);
	}

	if (!wraps) return [bendCurve(pa, pb, 0.26, 90)];
	const eastward = cities[from].lon > cities[to].lon;
	const [east, west] = eastward ? [from, to] : [to, from];
	const ends = flatFrame(layout.kind === 'globe' ? 'classic' : layout.kind).wrapEnds(
		cities[east],
		cities[west],
		layout.points[east],
		layout.points[west]
	);
	const out: [Point, Point] = eastward ? [pa, ends.right] : [pa, ends.left];
	const back: [Point, Point] = eastward ? [ends.left, pb] : [ends.right, pb];
	return [bendCurve(...out, 0.2, 40), bendCurve(...back, 0.2, 40)];
}

/**
 * Evenly spaced points along a route with their progress. A hop between curves that do not
 * touch (the map edge) repeats the same offset, which animates as an instant jump.
 */
export function sampleRoute(quads: readonly Quad[], stepsPerQuad = 14): PathSample[] {
	const lengths = quads.map((q) => quadLength(q));
	const total = lengths.reduce((a, b) => a + b, 0) || 1;
	const out: PathSample[] = [];
	let done = 0;
	quads.forEach((q, qi) => {
		for (let k = 0; k <= stepsPerQuad; k++) {
			const p = quadAt(q, k / stepsPerQuad);
			out.push({ ...p, offset: (done + lengths[qi] * (k / stepsPerQuad)) / total });
		}
		done += lengths[qi];
	});
	return out;
}

/** The points to follow from `from` to `to` on whichever map is showing (great circles on the globe). */
export function routeSamples(
	layout: MapLayout,
	cities: readonly MapCity[],
	edges: ReadonlyMap<string, EdgeLine>,
	from: CityId,
	to: CityId
): PathSample[] {
	if (layout.globe) return layout.globe.routeSamples(from, to);
	return sampleRoute(routeQuads(layout, cities, edges, from, to));
}

/** The same route as an SVG path (the visible part of it on the globe). */
export function routePath(
	layout: MapLayout,
	cities: readonly MapCity[],
	edges: ReadonlyMap<string, EdgeLine>,
	from: CityId,
	to: CityId
): string {
	if (layout.globe) return layout.globe.routePath(from, to);
	return routeQuads(layout, cities, edges, from, to).map(quadPath).join('');
}
/**
 * Where a pawn stands relative to its city: pawns sharing a city are laid out in seat order.
 * `locations[seat]` is where each pawn is.
 */
export function pawnSlot(locations: readonly CityId[], seat: PlayerId, city: CityId): Point {
	const here = locations.flatMap((loc, s) => (loc === city ? [s] : []));
	const index = Math.max(0, here.indexOf(seat));
	return pawnOffsets(Math.max(1, here.length))[index];
}

export const colorKey = (color: Color): string => color.toLowerCase();
