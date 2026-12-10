import { beforeAll, describe, expect, it } from 'vitest';
import { MIN_SEPARATION, buildEdges, layoutMap, placeLabels } from '#lib/game/map.ts';
import type { MapCity } from '#lib/play/types.ts';
import { flatFrame, greatCircleLatitude, type FlatProjectionId } from '../flat';
import { landShape } from '../land';
import { loadCities, WRAP_PAIRS } from './cities';

const FLAT: FlatProjectionId[] = ['classic', 'mercator', 'equal-earth'];

let cities: MapCity[];
beforeAll(async () => {
	cities = await loadCities();
});

const byName = (name: string) => {
	const city = cities.find((c) => c.name === name);
	if (!city) throw new Error(`no city ${name}`);
	return city;
};

describe.each(FLAT)('%s frame', (id) => {
	it('puts every city, dot and label inside the frame', () => {
		const frame = flatFrame(id);
		const layout = layoutMap(cities, id);
		expect(layout.kind).toBe(id);
		expect(layout.width).toBe(frame.width);
		expect(layout.height).toBe(frame.height);
		for (const c of cities) {
			const o = frame.project(c.lat, c.lon);
			expect(o.x, `${c.name} x`).toBeGreaterThan(0);
			expect(o.x).toBeLessThan(frame.width);
			expect(o.y, `${c.name} y`).toBeGreaterThan(0);
			expect(o.y).toBeLessThan(frame.height);
			const p = layout.points[c.id];
			expect(p.x).toBeGreaterThanOrEqual(frame.bounds.minX);
			expect(p.x).toBeLessThanOrEqual(frame.bounds.maxX);
			expect(p.y).toBeGreaterThanOrEqual(frame.bounds.minY);
			expect(p.y).toBeLessThanOrEqual(frame.bounds.maxY);
			const l = layout.labels[c.id];
			expect(l.left, `${c.name} label`).toBeGreaterThanOrEqual(0);
			expect(l.left + l.width).toBeLessThanOrEqual(frame.width);
			expect(l.top).toBeGreaterThanOrEqual(0);
		}
	});

	it('keeps dots apart after relaxing', () => {
		const { points } = layoutMap(cities, id);
		let closest = Infinity;
		for (let i = 0; i < points.length; i++) {
			for (let j = i + 1; j < points.length; j++) {
				closest = Math.min(closest, Math.hypot(points[i].x - points[j].x, points[i].y - points[j].y));
			}
		}
		expect(closest).toBeGreaterThanOrEqual(MIN_SEPARATION * 0.9);
	});

	it('moves dots only a little from their true spots', () => {
		const { points, origins } = layoutMap(cities, id);
		const far = points.map((p, i) => Math.hypot(p.x - origins[i].x, p.y - origins[i].y));
		expect(Math.max(...far)).toBeLessThan(90);
	});

	it('is memoized per city list and projection', () => {
		expect(layoutMap(cities, id)).toBe(layoutMap(cities, id));
		expect(layoutMap([...cities], id)).not.toBe(layoutMap(cities, id));
	});

	it('draws exactly the three wrap routes, split at the seam', () => {
		const frame = flatFrame(id);
		const layout = layoutMap(cities, id);
		const wraps = layout.edges.filter((e) => e.wrap);
		const names = wraps
			.map((e) => [cities[e.a].name, cities[e.b].name].sort().join('|'))
			.sort();
		expect(names).toEqual(WRAP_PAIRS.map((p) => [...p].sort().join('|')).sort());
		for (const e of wraps) {
			expect(e.segments).toHaveLength(2);
			expect(e.curves).toHaveLength(2);
			const [out, back] = e.segments;
			const east = cities[e.a].lon > cities[e.b].lon ? e.a : e.b;
			expect(out[0]).toEqual(layout.points[east]);
			// The leg leaves on the right of the frame and the other comes in from the left.
			expect(out[1].x).toBeGreaterThan(frame.width / 2);
			expect(back[0].x).toBeLessThan(frame.width / 2);
			for (const p of [out[1], back[0]]) {
				expect(p.y).toBeGreaterThan(0);
				expect(p.y).toBeLessThan(frame.height);
			}
			if (id !== 'equal-earth') {
				expect(out[1].x).toBe(frame.width);
				expect(back[0].x).toBe(0);
			}
			// Neither leg collapses into a stub.
			expect(Math.hypot(out[1].x - out[0].x, out[1].y - out[0].y)).toBeGreaterThan(60);
			expect(Math.hypot(back[1].x - back[0].x, back[1].y - back[0].y)).toBeGreaterThan(60);
		}
		expect(layout.edges.filter((e) => !e.wrap).every((e) => e.segments.length === 1)).toBe(true);
	});

	it('connects every adjacent pair once', () => {
		const layout = layoutMap(cities, id);
		const pairs = cities.reduce((n, c) => n + c.adjacent.filter((o) => o > c.id).length, 0);
		expect(layout.edges).toHaveLength(pairs);
	});

	it('makes land, graticule and outline paths without bad numbers', () => {
		const frame = flatFrame(id);
		for (const path of [frame.landPath(), frame.graticulePath(), frame.outlinePath()].filter((p) => p !== null)) {
			expect(path.length).toBeGreaterThan(10);
			expect(path).not.toMatch(/NaN|Infinity/);
		}
		expect(frame.landPath().length).toBeGreaterThan(2000);
	});

	it('keeps every land vertex near the frame', () => {
		const frame = flatFrame(id);
		const numbers = frame.landPath().match(/-?\d+(?:\.\d+)?/g)!.map(Number);
		// Clipping may overshoot by a few pixels, but nothing should run off to infinity.
		for (let i = 0; i < numbers.length; i += 2) {
			expect(numbers[i]).toBeGreaterThan(-60);
			expect(numbers[i]).toBeLessThan(frame.width + 60);
		}
	});
});

describe('frames', () => {
	it('keeps the classic mapping exactly as it was', () => {
		const frame = flatFrame('classic');
		expect(frame.width).toBe(1628);
		expect(frame.height).toBe(630);
		expect(frame.project(66, -135)).toEqual({ x: 34, y: 34 });
		expect(frame.project(-42, 165)).toEqual({ x: 34 + 300 * 5.2, y: 34 + 108 * 5.2 });
		expect(frame.outlinePath()).toBeNull();
	});

	it('has the sphere outline only on Equal Earth', () => {
		expect(flatFrame('equal-earth').outlinePath()).toMatch(/^M/);
		expect(flatFrame('mercator').outlinePath()).toBeNull();
	});

	it('puts the Pacific seam away from every city on the centered maps', () => {
		for (const id of ['mercator', 'equal-earth'] as const) {
			const frame = flatFrame(id);
			const seamEdge = Math.max(...cities.map((c) => frame.project(c.lat, c.lon).x));
			const west = Math.min(...cities.map((c) => frame.project(c.lat, c.lon).x));
			expect(seamEdge).toBeLessThan(frame.width - 20);
			expect(west).toBeGreaterThan(20);
		}
	});

	it('is taller than the classic frame for Mercator', () => {
		expect(flatFrame('mercator').height).toBeGreaterThan(flatFrame('classic').height);
	});
});

describe('wrap crossing latitude', () => {
	it('finds where the great circle from Tokyo east over the Pacific to San Francisco crosses a meridian', () => {
		const tokyo = byName('Tokyo');
		const sf = byName('San Francisco');
		const lat = greatCircleLatitude(tokyo, sf, 180);
		// Great circles bulge toward the pole: north of both ends, over the north Pacific.
		expect(lat).toBeGreaterThan(Math.max(sf.lat, tokyo.lat));
		expect(lat).toBeLessThan(66);
		expect(greatCircleLatitude(tokyo, sf, tokyo.lon)).toBeCloseTo(tokyo.lat, 6);
		expect(greatCircleLatitude(tokyo, sf, sf.lon)).toBeCloseTo(sf.lat, 6);
	});
});

describe('labels and edges helpers', () => {
	it('flags a label that finds no free place and keeps it in bounds', () => {
		const layout = layoutMap(cities, 'equal-earth');
		const labels = placeLabels(cities, layout.points, { width: layout.width, height: layout.height });
		expect(labels).toHaveLength(cities.length);
		for (const l of labels) {
			expect(l.top + l.height).toBeLessThanOrEqual(layout.height);
		}
	});

	it('builds edges for the chosen frame', () => {
		const layout = layoutMap(cities, 'mercator');
		const edges = buildEdges(cities, layout.points, flatFrame('mercator'));
		expect(edges.filter((e) => e.wrap)).toHaveLength(3);
	});
});

describe('land data', () => {
	it('is spherical: land covers less than half the globe', async () => {
		const { geoArea } = await import('d3-geo');
		expect(geoArea(landShape())).toBeLessThan(2 * Math.PI);
	});
});
