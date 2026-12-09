import { describe, expect, it } from 'vitest';
import {
	LON_MAX,
	LON_MIN,
	MAP_HEIGHT,
	MAP_WIDTH,
	MIN_SEPARATION,
	buildEdges,
	cubeOffsets,
	isWrapEdge,
	pawnOffsets,
	project,
	relax
} from '../map';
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
});
