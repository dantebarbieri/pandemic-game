// Land outlines for every map projection, decoded from the compact string in `land-data.ts`.

import { LAND_ENCODED, LAND_UNIT } from './land-data';

export interface LandShape {
	type: 'MultiPolygon';
	/** Polygons of rings of [lon, lat]; exterior rings run clockwise, the way d3-geo wants them. */
	coordinates: number[][][][];
}

const ALPHABET = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
const DIGITS = new Map([...ALPHABET].map((c, i) => [c, i]));

export function decodeLand(text: string, unit = LAND_UNIT): LandShape {
	const polygons: number[][][][] = [];
	let polygon: number[][][] = [];
	let ring: number[][] = [];
	let x = 0;
	let y = 0;
	let value = 0;
	let shift = 0;
	let onLat = false;

	const closeRing = () => {
		if (ring.length === 0) return;
		ring.push(ring[0]);
		polygon.push(ring);
		ring = [];
	};

	for (let i = 0; i < text.length; i++) {
		const ch = text[i];
		if (ch === '.' || ch === '|') {
			closeRing();
			if (ch === '|') {
				polygons.push(polygon);
				polygon = [];
			}
			continue;
		}
		const digit = DIGITS.get(ch);
		if (digit === undefined) throw new Error(`Bad land data at ${i}`);
		value += (digit & 31) * 2 ** shift;
		shift += 5;
		if (digit >= 32) continue;
		const delta = value % 2 === 0 ? value / 2 : -(value + 1) / 2;
		value = 0;
		shift = 0;
		if (!onLat) {
			x += delta;
		} else {
			y += delta;
			ring.push([+(x * unit).toFixed(3), +(y * unit).toFixed(3)]);
		}
		onLat = !onLat;
	}
	closeRing();
	if (polygon.length > 0) polygons.push(polygon);
	return { type: 'MultiPolygon', coordinates: polygons };
}

let cached: LandShape | null = null;

/** The decoded land, shared by every projection. */
export function landShape(): LandShape {
	return (cached ??= decodeLand(LAND_ENCODED));
}
