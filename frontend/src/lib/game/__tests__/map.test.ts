import { describe, expect, it } from 'vitest';
import {
	LON_MAX,
	LON_MIN,
	MAP_HEIGHT,
	MAP_WIDTH,
	MIN_SEPARATION,
	bendCurve,
	buildEdges,
	cubeOffsets,
	isWrapEdge,
	labelFont,
	nextCity,
	pawnOffsets,
	placeLabels,
	project,
	relax
} from '../map';
import { flatFrame } from '#lib/map/flat.ts';
import type { MapCity } from '#lib/play/types.ts';

function city(id: number, name: string, lat: number, lon: number, adjacent: number[]): MapCity {
	return { id, name, color: 'Blue', country: '', population: 0, density: 0, lat, lon, adjacent };
}

describe('project', () => {
	it('places west to the left and north to the top', () => {
		const sf = project(37.8, -122.4);
		const tokyo = project(35.7, 139.7);
		const sydney = project(-33.9, 151.2);
		expect(sf.x).toBeLessThan(tokyo.x);
		expect(sf.y).toBeLessThan(sydney.y);
	});

	it('maps the longitude bounds onto the padded canvas', () => {
		expect(project(0, LON_MIN).x).toBeCloseTo(project(0, LON_MIN + 1).x - 5.2, 5);
		expect(project(0, LON_MAX).x).toBeLessThan(MAP_WIDTH);
		expect(project(0, LON_MIN).x).toBeGreaterThan(0);
		expect(MAP_HEIGHT).toBeGreaterThan(0);
	});
});

describe('wrap-around edges', () => {
	const cities = [
		city(0, 'San Francisco', 37.8, -122.4, [1, 2]),
		city(1, 'Tokyo', 35.7, 139.7, [0]),
		city(2, 'Los Angeles', 34.1, -118.2, [0, 3]),
		city(3, 'Sydney', -33.9, 151.2, [2])
	];
	const points = cities.map((c) => project(c.lat, c.lon));
	const edges = buildEdges(cities, points);

	it('detects edges that cross the antimeridian', () => {
		expect(isWrapEdge(cities[0], cities[1])).toBe(true);
		expect(isWrapEdge(cities[2], cities[3])).toBe(true);
		expect(isWrapEdge(cities[0], cities[2])).toBe(false);
	});

	it('draws each undirected edge once', () => {
		expect(edges).toHaveLength(3);
	});

	it('splits a wrapping edge into a segment leaving the east side and one entering the west side', () => {
		const wrap = edges.find((e) => e.a === 0 && e.b === 1);
		expect(wrap?.wrap).toBe(true);
		expect(wrap?.segments).toHaveLength(2);
		const [out, back] = wrap!.segments;
		expect(out[0]).toEqual(points[1]);
		expect(out[1].x).toBe(MAP_WIDTH);
		expect(back[0].x).toBe(0);
		expect(back[1]).toEqual(points[0]);
		expect(out[1].y).toBeCloseTo(back[0].y, 6);
	});

	it('keeps ordinary edges as one straight segment', () => {
		const plain = edges.find((e) => e.a === 0 && e.b === 2);
		expect(plain?.wrap).toBe(false);
		expect(plain?.segments).toEqual([[points[0], points[2]]]);
	});
});

describe('relax', () => {
	it('separates points that start on top of each other', () => {
		const origin = { x: 200, y: 200 };
		const out = relax([origin, { ...origin }, { x: 205, y: 203 }]);
		for (let i = 0; i < out.length; i++) {
			for (let j = i + 1; j < out.length; j++) {
				expect(Math.hypot(out[i].x - out[j].x, out[i].y - out[j].y)).toBeGreaterThan(MIN_SEPARATION * 0.9);
			}
		}
	});

	it('leaves well-spaced points nearly where they are', () => {
		const pts = [
			{ x: 100, y: 100 },
			{ x: 300, y: 100 }
		];
		const out = relax(pts);
		expect(out[0].x).toBeCloseTo(100, 3);
		expect(out[1].x).toBeCloseTo(300, 3);
	});
});

describe('marker offsets', () => {
	it('fans pawns symmetrically above the dot', () => {
		const offsets = pawnOffsets(3);
		expect(offsets).toHaveLength(3);
		expect(offsets[0].x).toBeCloseTo(-offsets[2].x, 6);
		expect(offsets.every((o) => o.y < 0)).toBe(true);
	});

	it('shows at most three cube pips per colour', () => {
		expect(cubeOffsets(0, 3)).toHaveLength(3);
		expect(cubeOffsets(2, 9)).toHaveLength(3);
		expect(cubeOffsets(1, 0)).toHaveLength(0);
	});

	it('keeps earlier cubes where they are as a pile grows', () => {
		const two = cubeOffsets(3, 2);
		expect(cubeOffsets(3, 3).slice(0, 2)).toEqual(two);
	});

	it('gives each colour its own pile', () => {
		const firsts = [0, 1, 2, 3].map((c) => cubeOffsets(c, 1)[0]);
		const keys = new Set(firsts.map((p) => `${p.x},${p.y}`));
		expect(keys.size).toBe(4);
	});
});

describe('curved routes', () => {
	it('bows towards the top of the map in either direction', () => {
		const a = { x: 100, y: 300 };
		const b = { x: 400, y: 260 };
		const fwd = bendCurve(a, b);
		const back = bendCurve(b, a);
		const chordY = (a.y + b.y) / 2;
		expect(fwd.c.y).toBeLessThan(chordY);
		expect(back.c.y).toBeCloseTo(fwd.c.y, 6);
		expect(back.c.x).toBeCloseTo(fwd.c.x, 6);
	});

	it('caps the bend so long routes stay gentle', () => {
		const a = { x: 0, y: 300 };
		const b = { x: 1000, y: 300 };
		const q = bendCurve(a, b, 0.2, 22);
		expect(Math.abs(q.c.y - 300)).toBeCloseTo(22, 6);
	});

	it('is well defined for coincident points', () => {
		const p = { x: 50, y: 50 };
		const q = bendCurve(p, { ...p });
		expect(Number.isFinite(q.c.x) && Number.isFinite(q.c.y)).toBe(true);
	});

	it('draws one curve per segment', () => {
		const cities = [
			city(0, 'West', 30, -120, [1, 2]),
			city(1, 'East', 35, 140, [0]),
			city(2, 'Near', 20, -100, [0])
		];
		const points = cities.map((c) => project(c.lat, c.lon));
		for (const e of buildEdges(cities, points)) {
			expect(e.curves).toHaveLength(e.segments.length);
			expect(e.curves[0].a).toEqual(e.segments[0][0]);
			expect(e.curves[0].b).toEqual(e.segments[0][1]);
		}
	});

	it('crosses the map edge between the two heights of a wrapping route', () => {
		const east = { lat: 35, lon: 140 };
		const west = { lat: -33, lon: -118 };
		const pe = project(east.lat, east.lon);
		const pw = project(west.lat, west.lon);
		const ends = flatFrame('classic').wrapEnds(east, west, pe, pw);
		expect(ends.right.x).toBe(MAP_WIDTH);
		expect(ends.left.x).toBe(0);
		expect(ends.right.y).toBe(ends.left.y);
		expect(ends.right.y).toBeGreaterThan(Math.min(pe.y, pw.y));
		expect(ends.right.y).toBeLessThan(Math.max(pe.y, pw.y));
	});
});

describe('label placement', () => {
	const spread = [
		city(0, 'Alpha', 40, -100, []),
		city(1, 'Beta', 10, 0, []),
		city(2, 'Gamma', -20, 100, [])
	];

	it('puts a lone label under its dot', () => {
		const points = spread.map((c) => project(c.lat, c.lon));
		const labels = placeLabels(spread, points);
		for (const [i, l] of labels.entries()) {
			expect(l.clash).toBe(false);
			expect(l.anchor).toBe('middle');
			expect(l.x).toBeCloseTo(points[i].x, 6);
			expect(l.y).toBeGreaterThan(points[i].y);
		}
	});

	it('moves a label away from a neighbouring dot instead of overlapping it', () => {
		const pair = [city(0, 'Northtown', 10, 10, []), city(1, 'Southtown', 9, 10, [])];
		const points = [
			{ x: 600, y: 300 },
			{ x: 600, y: 330 }
		];
		const [a, b] = placeLabels(pair, points);
		expect(a.clash).toBe(false);
		expect(b.clash).toBe(false);
		const apart =
			a.left + a.width <= b.left || b.left + b.width <= a.left || a.top + a.height <= b.top || b.top + b.height <= a.top;
		expect(apart).toBe(true);
		expect(a.top).toBeLessThan(points[0].y - 17);
	});

	it('flags a label that has nowhere to go', () => {
		const crowd = Array.from({ length: 12 }, (_, i) => city(i, 'Crowded city', 0, 0, []));
		const points = crowd.map(() => ({ x: 800, y: 300 }));
		expect(placeLabels(crowd, points).some((l) => l.clash)).toBe(true);
	});

	it('shrinks the labels a little as the map is zoomed in, never below a fraction of the base', () => {
		expect(labelFont(1)).toBeGreaterThan(labelFont(2));
		expect(labelFont(2)).toBeGreaterThan(labelFont(4));
		expect(labelFont(0.5)).toBe(labelFont(1));
		expect(labelFont(4)).toBeGreaterThan(labelFont(1) / 4);
	});
});

describe('arrow-key navigation', () => {
	const points = [
		{ x: 500, y: 300 },
		{ x: 600, y: 310 },
		{ x: 800, y: 300 },
		{ x: 480, y: 200 },
		{ x: 510, y: 420 }
	];

	it('chooses the nearest city in the pressed direction', () => {
		expect(nextCity(points, 0, 'right')).toBe(1);
		expect(nextCity(points, 0, 'up')).toBe(3);
		expect(nextCity(points, 0, 'down')).toBe(4);
		expect(nextCity(points, 1, 'left')).toBe(0);
	});

	it('returns null when nothing lies that way', () => {
		expect(nextCity(points, 2, 'right')).toBeNull();
		expect(nextCity(points, 0, 'left')).toBeNull();
	});

	it('can be limited to a subset', () => {
		expect(nextCity(points, 0, 'right', [2, 4])).toBe(2);
		expect(nextCity(points, 0, 'right', [])).toBeNull();
	});
});
