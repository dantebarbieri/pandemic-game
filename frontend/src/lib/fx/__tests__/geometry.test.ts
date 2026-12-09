import { describe, expect, it } from 'vitest';
import { MAP_WIDTH } from '#lib/game/map.ts';
import { indexEdges, quadAt, quadLength, routeQuads, sampleRoute } from '../geometry';
import { CITIES, LAYOUT } from './fixtures';

const edges = indexEdges(LAYOUT.edges);
const route = (from: number, to: number) => routeQuads(LAYOUT, CITIES, edges, from, to);
const near = (a: { x: number; y: number }, b: { x: number; y: number }) => Math.hypot(a.x - b.x, a.y - b.y) < 0.01;

describe('routeQuads', () => {
	it('follows the drawn route in either direction', () => {
		const [forward] = route(0, 1);
		const [back] = route(1, 0);
		expect(near(forward.a, LAYOUT.points[0])).toBe(true);
		expect(near(forward.b, LAYOUT.points[1])).toBe(true);
		expect(near(back.a, LAYOUT.points[1])).toBe(true);
		expect(near(back.b, LAYOUT.points[0])).toBe(true);
	});

	it('flies an arc between cities that are not neighbours', () => {
		const quads = route(0, 3);
		expect(quads).toHaveLength(1);
		expect(near(quads[0].a, LAYOUT.points[0])).toBe(true);
		expect(near(quads[0].b, LAYOUT.points[3])).toBe(true);
		expect(quadLength(quads[0])).toBeGreaterThan(Math.hypot(LAYOUT.points[3].x - LAYOUT.points[0].x, LAYOUT.points[3].y - LAYOUT.points[0].y));
	});

	it('leaves one edge of the map and re-enters on the other for wrap routes, whichever way round', () => {
		for (const [from, to, edgeFirst] of [
			[4, 5, MAP_WIDTH],
			[5, 4, 0]
		] as const) {
			const quads = route(from, to);
			expect(quads).toHaveLength(2);
			expect(near(quads[0].a, LAYOUT.points[from])).toBe(true);
			expect(quads[0].b.x).toBeCloseTo(edgeFirst);
			expect(quads[1].a.x).toBeCloseTo(MAP_WIDTH - edgeFirst);
			expect(near(quads[1].b, LAYOUT.points[to])).toBe(true);
			expect(quads[0].b.y).toBeCloseTo(quads[1].a.y);
		}
	});

	it('flies a wrapping arc for non-neighbours across the Pacific', () => {
		const quads = route(4, 0);
		expect(quads).toHaveLength(2);
		expect(near(quads[1].b, LAYOUT.points[0])).toBe(true);
	});
});

describe('sampleRoute', () => {
	it('spans offsets 0 to 1 monotonically and repeats an offset at a map-edge jump', () => {
		const samples = sampleRoute(route(4, 5), 6);
		expect(samples[0].offset).toBe(0);
		expect(samples[samples.length - 1].offset).toBeCloseTo(1);
		for (let i = 1; i < samples.length; i++) expect(samples[i].offset).toBeGreaterThanOrEqual(samples[i - 1].offset);
		const jumps = samples.filter((s, i) => i > 0 && s.offset === samples[i - 1].offset);
		expect(jumps).toHaveLength(1);
	});

	it('quadAt hits the end points', () => {
		const [q] = route(0, 1);
		expect(near(quadAt(q, 0), q.a)).toBe(true);
		expect(near(quadAt(q, 1), q.b)).toBe(true);
	});
});
