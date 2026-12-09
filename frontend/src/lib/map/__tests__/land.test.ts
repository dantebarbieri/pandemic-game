import { geoArea, geoContains } from 'd3-geo';
import { describe, expect, it } from 'vitest';
import { LAND_ENCODED } from '../land-data';
import { decodeLand, landShape } from '../land';

describe('land data', () => {
	it('stays small', () => {
		expect(LAND_ENCODED.length).toBeLessThan(20_000);
	});

	it('decodes closed rings inside the lon/lat range', () => {
		const land = landShape();
		expect(land.coordinates.length).toBeGreaterThan(50);
		for (const polygon of land.coordinates) {
			for (const ring of polygon) {
				expect(ring.length).toBeGreaterThanOrEqual(4);
				expect(ring[0]).toEqual(ring[ring.length - 1]);
				for (const [lon, lat] of ring) {
					expect(lon).toBeGreaterThanOrEqual(-180.001);
					expect(lon).toBeLessThanOrEqual(180.001);
					expect(lat).toBeGreaterThanOrEqual(-90.001);
					expect(lat).toBeLessThanOrEqual(90.001);
				}
			}
		}
	});

	it('is wound for d3: the land covers a small part of the sphere, not the rest of it', () => {
		const area = geoArea(landShape());
		expect(area).toBeGreaterThan(2);
		expect(area).toBeLessThan(4.5);
	});

	it('puts known places on land and in the sea', () => {
		const land = landShape();
		expect(geoContains(land, [2.35, 48.85])).toBe(true); // Paris
		expect(geoContains(land, [151.2, -33.9])).toBe(true); // Sydney
		expect(geoContains(land, [0, -80])).toBe(true); // Antarctica
		expect(geoContains(land, [-40, 30])).toBe(false); // mid Atlantic
		expect(geoContains(land, [-150, 0])).toBe(false); // Pacific
	});

	it('round-trips a hand-made ring', () => {
		const A = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
		const digit = (n: number) => {
			let v = n >= 0 ? n * 2 : -n * 2 - 1;
			let out = '';
			do {
				const chunk = v & 31;
				v = Math.floor(v / 32);
				out += A[v > 0 ? chunk + 32 : chunk];
			} while (v > 0);
			return out;
		};
		// (1,2) (3,-1) (0,0) in steps of 0.5
		const text = [2, 4, 4, -6, -6, 2].map(digit).join('');
		expect(decodeLand(text, 0.5).coordinates).toEqual([[[[1, 2], [3, -1], [0, 0], [1, 2]]]]);
	});
});
