import { describe, expect, it } from 'vitest';
import { SKY_H, SKY_W, motifUrl, skylinePath } from '../skyline';
import { formatPopulation, initialOf, markerPath, seatColor, SEAT_COLORS } from '#lib/game/info.ts';

describe('formatPopulation', () => {
	it('abbreviates millions, thousands and small numbers', () => {
		expect(formatPopulation(22_300_000)).toBe('22M');
		expect(formatPopulation(4_900_000)).toBe('4.9M');
		expect(formatPopulation(850_400)).toBe('850K');
		expect(formatPopulation(640)).toBe('640');
	});

	it('shows a dash for missing values', () => {
		expect(formatPopulation(0)).toBe('\u2013');
		expect(formatPopulation(Number.NaN)).toBe('\u2013');
	});
});

describe('seat avatars', () => {
	it('uses the first character of a trimmed name, or a placeholder', () => {
		expect(initialOf('  ada ')).toBe('A');
		expect(initialOf('\u00e9lan')).toBe('\u00c9');
		expect(initialOf('   ')).toBe('?');
	});

	it('cycles through the palette without throwing on odd seats', () => {
		expect(seatColor(0)).toBe(SEAT_COLORS[0]);
		expect(seatColor(SEAT_COLORS.length)).toBe(SEAT_COLORS[0]);
		expect(seatColor(-1)).toBe(SEAT_COLORS[SEAT_COLORS.length - 1]);
	});
});

describe('skylinePath', () => {
	const shapes = ['circle', 'triangle', 'square', 'diamond'] as const;

	it('is deterministic per seed and shape', () => {
		for (const s of shapes) expect(skylinePath(7, s)).toBe(skylinePath(7, s));
		expect(skylinePath(7, 'circle')).not.toBe(skylinePath(8, 'circle'));
		expect(skylinePath(7, 'circle')).not.toBe(skylinePath(7, 'square'));
	});

	it('produces finite coordinates that stand on the baseline inside the viewBox', () => {
		for (const s of shapes) {
			for (let seed = 0; seed < 60; seed++) {
				const d = skylinePath(seed, s);
				expect(d).toMatch(/^M-?\d/);
				const nums = (d.match(/-?\d+(?:\.\d+)?/g) ?? []).map(Number);
				expect(nums.every(Number.isFinite)).toBe(true);
				expect(nums.every((v) => v <= SKY_W + 2)).toBe(true);
				expect(d.includes(`${SKY_H}`)).toBe(true);
			}
		}
	});
});

describe('motifUrl', () => {
	it('builds an encoded data URL from the shape path', () => {
		const url = motifUrl((x, y, r) => markerPath('diamond', x, y, r));
		expect(url.startsWith('url("data:image/svg+xml,')).toBe(true);
		expect(decodeURIComponent(url)).toContain('<path d="M');
	});
});
