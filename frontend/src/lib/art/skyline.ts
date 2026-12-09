// Deterministic skyline silhouettes for city cards. Each disease colour gets its own building
// vocabulary (towers, domes, minarets, stepped roofs) so the four regions read apart at a glance.

import type { MarkerShape } from '#lib/game/info.ts';

export const SKY_W = 100;
export const SKY_H = 36;

const SALT: Record<MarkerShape, number> = { circle: 11, triangle: 23, square: 37, diamond: 53 };

function mulberry32(seed: number) {
	let a = seed >>> 0;
	return () => {
		a = (a + 0x6d2b79f5) >>> 0;
		let t = a;
		t = Math.imul(t ^ (t >>> 15), t | 1);
		t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
	};
}

const n = (v: number) => Number(v.toFixed(1));

/** SVG path (viewBox `0 0 SKY_W SKY_H`) of a skyline that stands on the bottom edge. */
export function skylinePath(seed: number, shape: MarkerShape): string {
	const rnd = mulberry32(Math.imul(seed + 1, 2654435761) ^ (SALT[shape] * 977));
	const base = SKY_H;
	let x = -2;
	let d = '';
	while (x < SKY_W) {
		const w = 5 + Math.floor(rnd() * 7);
		const x2 = Math.min(x + w, SKY_W);
		const left = Math.max(x, 0);
		const mid = (left + x2) / 2;
		const span = x2 - left;
		if (shape === 'circle') {
			const top = base - (10 + Math.floor(rnd() * 20));
			d += `M${n(left)} ${base}V${top}H${n(x2)}V${base}Z`;
			if (rnd() < 0.35 && span > 3) d += `M${n(mid - 0.4)} ${top}V${top - 5}h0.8V${top}Z`;
		} else if (shape === 'triangle') {
			const top = base - (6 + Math.floor(rnd() * 11));
			if (rnd() < 0.4 && span > 4) {
				const r = span / 2;
				d += `M${n(left)} ${base}V${n(top + r)}A${n(r)} ${n(r)} 0 0 1 ${n(x2)} ${n(top + r)}V${base}Z`;
			} else {
				d += `M${n(left)} ${base}V${top}H${n(x2)}V${base}Z`;
			}
		} else if (shape === 'square') {
			if (rnd() < 0.4 && span > 3) {
				const top = base - (18 + Math.floor(rnd() * 14));
				const half = Math.min(span / 2, 1.6);
				d += `M${n(mid - half)} ${base}V${top + 4}L${n(mid)} ${top}L${n(mid + half)} ${top + 4}V${base}Z`;
			} else {
				const top = base - (8 + Math.floor(rnd() * 10));
				const r = span / 2;
				d += `M${n(left)} ${base}V${n(top + r)}A${n(r)} ${n(r)} 0 0 1 ${n(x2)} ${n(top + r)}V${base}Z`;
			}
		} else {
			const top = base - (9 + Math.floor(rnd() * 14));
			d += `M${n(left)} ${base}V${top + 3}L${n(left - 0.8)} ${top + 4}L${n(mid)} ${top - 2}L${n(x2 + 0.8)} ${top + 4}L${n(x2)} ${top + 3}V${base}Z`;
		}
		x = x2 + Math.floor(rnd() * 3);
	}
	return d;
}

/** Tileable background of the disease shape, as a CSS `url(...)` value. */
export function motifUrl(path: (cx: number, cy: number, r: number) => string, fill = '#ffffff'): string {
	const svg =
		`<svg xmlns="http://www.w3.org/2000/svg" width="22" height="22" viewBox="0 0 22 22" fill="${fill}">` +
		`<path d="${path(5.5, 5.5, 2.6)}"/><path d="${path(16.5, 16.5, 2.6)}"/></svg>`;
	return `url("data:image/svg+xml,${encodeURIComponent(svg)}")`;
}
