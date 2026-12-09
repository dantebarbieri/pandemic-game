import { beforeAll, describe, expect, it } from 'vitest';
import { layoutMap } from '#lib/game/map.ts';
import type { MapCity } from '#lib/play/types.ts';
import { GlobeLayouter, rotationFor } from '#lib/map/globe.ts';
import { loadCities } from '../../map/__tests__/cities';
import { indexEdges, routePath, routeQuads, routeSamples } from '../geometry';

let cities: MapCity[];
beforeAll(async () => {
	cities = await loadCities();
});

const id = (name: string) => cities.find((c) => c.name === name)!.id;

describe.each(['classic', 'mercator', 'equal-earth'] as const)('routes on the %s map', (kind) => {
	it('splits a wrap route at the seam, whichever way round', () => {
		const layout = layoutMap(cities, kind);
		const edges = indexEdges(layout.edges);
		for (const [west, east] of [
			['San Francisco', 'Tokyo'],
			['Los Angeles', 'Sydney']
		]) {
			// Eastward from the Asian side runs off the right of the map; the reverse leaves on the left.
			const out = routeQuads(layout, cities, edges, id(east), id(west));
			const back = routeQuads(layout, cities, edges, id(west), id(east));
			expect(out).toHaveLength(2);
			expect(back).toHaveLength(2);
			expect(out[0].b.x).toBeGreaterThan(layout.width / 2);
			expect(out[1].a.x).toBeLessThan(layout.width / 2);
			expect(back[0].b.x).toBeLessThan(layout.width / 2);
			expect(back[1].a.x).toBeGreaterThan(layout.width / 2);
		}
	});

	it('flies a plain arc between two cities on the same side', () => {
		const layout = layoutMap(cities, kind);
		const quads = routeQuads(layout, cities, indexEdges(layout.edges), id('Paris'), id('Tokyo'));
		expect(quads).toHaveLength(1);
		expect(routeSamples(layout, cities, indexEdges(layout.edges), id('Paris'), id('Tokyo')).length).toBeGreaterThan(5);
		expect(routePath(layout, cities, indexEdges(layout.edges), id('Paris'), id('Tokyo'))).toMatch(/^M/);
	});
});

describe('routes on the globe', () => {
	it('come from the layout great circles and need no quads', () => {
		const layout = new GlobeLayouter().layout(cities, { rot: rotationFor(20, 40), zoom: 1, size: 'wide' }, true);
		const edges = indexEdges(layout.edges);
		const samples = routeSamples(layout, cities, edges, id('Paris'), id('London'));
		expect(samples[0].x).toBeCloseTo(layout.points[id('Paris')].x, 3);
		expect(samples[samples.length - 1].x).toBeCloseTo(layout.points[id('London')].x, 3);
		expect(routePath(layout, cities, edges, id('Paris'), id('London'))).toMatch(/^M/);
	});

	it('flag a flight to the far side as hidden instead of failing', () => {
		const layout = new GlobeLayouter().layout(cities, { rot: rotationFor(20, 40), zoom: 1, size: 'wide' }, true);
		const edges = indexEdges(layout.edges);
		const samples = routeSamples(layout, cities, edges, id('Paris'), id('Sydney'));
		expect(samples[0].hidden).toBe(false);
		expect(samples[samples.length - 1].hidden).toBe(true);
		expect(samples.every((s) => Number.isFinite(s.x) && Number.isFinite(s.y))).toBe(true);
	});
});
