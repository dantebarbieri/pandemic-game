import { beforeAll, describe, expect, it } from 'vitest';
import { MIN_SEPARATION } from '#lib/game/map.ts';
import type { MapCity } from '#lib/play/types.ts';
import {
	FADE_ANGLE,
	GLOBE_FRAMES,
	GlobeLayouter,
	HIDE_ANGLE,
	Turner,
	angleFromCentre,
	centreOf,
	clampZoom,
	dragRotation,
	framingPoint,
	globeProjection,
	levelled,
	rotationFor,
	turnBy,
	turnDuration,
	turnPath,
	turnTarget,
	wrapLongitude,
	type GlobeSize,
	type Rotation,
	type TurnerClock
} from '../globe';
import { loadCities } from './cities';

let cities: MapCity[];
beforeAll(async () => {
	cities = await loadCities();
});

const city = (name: string) => cities.find((c) => c.name === name)!;
const near = (a: number, b: number, digits = 4) => expect(a).toBeCloseTo(b, digits);

describe('rotation helpers', () => {
	it('wraps longitudes into -180..180', () => {
		expect(wrapLongitude(190)).toBeCloseTo(-170);
		expect(wrapLongitude(-190)).toBeCloseTo(170);
		expect(wrapLongitude(540)).toBeCloseTo(-180);
		expect(wrapLongitude(0)).toBe(0);
	});

	it('centres a position and reads it back', () => {
		const rot = rotationFor(2.35, 48.85);
		const [lon, lat] = centreOf(rot);
		near(lon, 2.35);
		near(lat, 48.85);
		expect(rot[2]).toBe(0);
	});

	it('keeps the pole out of reach and north up', () => {
		const rot = rotationFor(10, 120);
		expect(centreOf(rot)[1]).toBeLessThanOrEqual(85.0001);
		expect(rot[2]).toBe(0);
	});

	it('turns by whole degrees for the keyboard and stays north-up', () => {
		const start = rotationFor(0, 0);
		const east = turnBy(start, 10, 0);
		near(centreOf(east)[0], 10);
		const north = turnBy(start, 0, 30);
		near(centreOf(north)[1], 30);
		expect(north[2]).toBe(0);
		near(centreOf(turnBy(rotationFor(175, 0), 10, 0))[0], -175);
		expect(centreOf(turnBy(rotationFor(0, 80), 0, 30))[1]).toBeLessThanOrEqual(85.0001);
	});

	it('levels a rolled view without moving its centre', () => {
		const rolled: Rotation = [-40, -20, 25];
		const [lon, lat] = centreOf(rolled);
		const flat = levelled(rolled);
		expect(flat[2]).toBe(0);
		near(centreOf(flat)[0], lon);
		near(centreOf(flat)[1], lat);
	});

	it('clamps zoom to the allowed range', () => {
		expect(clampZoom(0.2)).toBe(1);
		expect(clampZoom(2)).toBe(2);
		expect(clampZoom(9)).toBe(3);
	});

	it('measures the angle from the centre', () => {
		const rot = rotationFor(0, 0);
		near(angleFromCentre(rot, 0, 0), 0);
		near(angleFromCentre(rot, 90, 0), 90);
		near(angleFromCentre(rot, 180, 0), 180);
	});

	it('only asks for a turn when a place is far from the centre', () => {
		const rot = rotationFor(0, 0);
		expect(turnTarget(rot, 20, 10)).toBeNull();
		const target = turnTarget(rot, 120, 10);
		expect(target).not.toBeNull();
		near(centreOf(target!)[0], 120);
		expect(turnTarget(rot, 40, 0, 30)).not.toBeNull();
	});

	it('frames two places by their midpoint, or the second when they are far apart', () => {
		const [lon, lat] = framingPoint([0, 0], [60, 0]);
		near(lon, 30);
		near(lat, 0);
		expect(framingPoint([0, 0], [170, 0])).toEqual([170, 0]);
	});
});

describe('turning', () => {
	it('takes the short way round the antimeridian', () => {
		const from = rotationFor(170, 10);
		const to = rotationFor(-170, 10);
		const path = turnPath(from, to);
		near(path.angle, 20 * Math.cos((10 * Math.PI) / 180), 0);
		const mid = path.at(0.5);
		const lon = centreOf(mid)[0];
		expect(Math.abs(wrapLongitude(lon - 180))).toBeLessThan(2);
	});

	it('keeps north up all along the way and ends exactly on target', () => {
		const from = rotationFor(-100, 60);
		const to = rotationFor(80, -30);
		const path = turnPath(from, to);
		for (const t of [0, 0.25, 0.5, 0.75, 1]) {
			expect(path.at(t)[2]).toBeCloseTo(0, 6);
		}
		const end = path.at(1);
		near(wrapLongitude(centreOf(end)[0]), 80);
		near(centreOf(end)[1], -30);
	});

	it('unwinds a roll while turning', () => {
		const path = turnPath([0, 0, 40], rotationFor(0, 0));
		expect(path.at(1)[2]).toBeCloseTo(0, 6);
	});

	it('takes no time at all under reduced motion, and a bounded time otherwise', () => {
		expect(turnDuration(120, true)).toBe(0);
		expect(turnDuration(0, false)).toBeGreaterThanOrEqual(300);
		expect(turnDuration(180, false)).toBeLessThanOrEqual(900);
		expect(turnDuration(90, false)).toBeGreaterThan(turnDuration(10, false));
	});
});

function fakeClock() {
	let now = 0;
	let next = 1;
	const queue = new Map<number, () => void>();
	const clock: TurnerClock = {
		now: () => now,
		request: (cb) => {
			const id = next++;
			queue.set(id, cb);
			return id;
		},
		cancel: (id) => void queue.delete(id)
	};
	return {
		clock,
		pending: () => queue.size,
		tick(ms: number) {
			now += ms;
			const callbacks = [...queue.values()];
			queue.clear();
			callbacks.forEach((cb) => cb());
		}
	};
}

describe('Turner', () => {
	const from = rotationFor(0, 0);
	const to = rotationFor(90, 20);

	it('snaps in one frame when the duration is zero (reduced motion)', () => {
		const { clock, pending } = fakeClock();
		const turner = new Turner(clock);
		const frames: Rotation[] = [];
		let done = 0;
		turner.turn(from, to, 0, (r) => frames.push(r), () => done++);
		expect(frames).toEqual([to]);
		expect(done).toBe(1);
		expect(pending()).toBe(0);
		expect(turner.running).toBe(false);
	});

	it('plays intermediate frames and ends on the exact target', () => {
		const fake = fakeClock();
		const turner = new Turner(fake.clock);
		const frames: Rotation[] = [];
		let done = 0;
		turner.turn(from, to, 400, (r) => frames.push(r), () => done++);
		expect(turner.running).toBe(true);
		fake.tick(100);
		fake.tick(100);
		expect(frames.length).toBe(2);
		expect(done).toBe(0);
		fake.tick(300);
		expect(frames[frames.length - 1]).toEqual(to);
		expect(done).toBe(1);
		expect(turner.running).toBe(false);
	});

	it('drops the running turn when a new one starts or it is cancelled', () => {
		const fake = fakeClock();
		const turner = new Turner(fake.clock);
		let first = 0;
		turner.turn(from, to, 400, () => first++);
		turner.turn(to, from, 400, () => {});
		expect(fake.pending()).toBe(1);
		fake.tick(500);
		expect(first).toBe(0);
		turner.turn(from, to, 400, () => {});
		turner.cancel();
		expect(fake.pending()).toBe(0);
		expect(turner.running).toBe(false);
	});
});

describe('dragging', () => {
	const size: GlobeSize = 'wide';
	const frame = GLOBE_FRAMES[size];

	it('keeps the grabbed spot under the finger', () => {
		for (const zoom of [1, 2]) {
			for (const rot of [rotationFor(0, 20), rotationFor(-80, -15), rotationFor(140, 45)]) {
				const from = { x: frame.width / 2 + 60, y: frame.height / 2 - 40 };
				const to = { x: frame.width / 2 - 90, y: frame.height / 2 + 70 };
				const before = globeProjection(rot, size, zoom);
				const grabbed = before.invert!([from.x, from.y])!;
				const next = dragRotation(rot, from, to, size, zoom);
				const after = globeProjection(next, size, zoom)(grabbed)!;
				expect(after[0]).toBeCloseTo(to.x, 2);
				expect(after[1]).toBeCloseTo(to.y, 2);
			}
		}
	});

	it('does nothing for a drag that does not move', () => {
		const rot = rotationFor(30, 30);
		const p = { x: frame.width / 2 + 20, y: frame.height / 2 };
		const next = dragRotation(rot, p, p, size, 1);
		near(centreOf(next)[0], 30, 6);
		near(centreOf(next)[1], 30, 6);
	});

	it('survives grabbing outside the sphere', () => {
		const next = dragRotation(rotationFor(0, 0), { x: 5, y: 5 }, { x: 40, y: 80 }, size, 1);
		expect(next.every(Number.isFinite)).toBe(true);
	});
});

describe('GlobeLayouter', () => {
	const ROTATIONS: Rotation[] = [rotationFor(2, 48), rotationFor(-100, 30), rotationFor(135, 10), rotationFor(170, -30), rotationFor(0, 80)];

	it.each(['compact', 'wide'] as const)('shows exactly the near side, with %s frame', (size) => {
		const layouter = new GlobeLayouter();
		for (const rot of ROTATIONS) {
			const layout = layouter.layout(cities, { rot, zoom: 1, size });
			const centre = centreOf(rot);
			cities.forEach((c, i) => {
				const angle = angleFromCentre(rot, c.lon, c.lat);
				expect(layout.visible[i], `${c.name} at ${angle.toFixed(1)}`).toBe(angle < HIDE_ANGLE);
				if (angle <= FADE_ANGLE) expect(layout.fade[i]).toBe(1);
				if (angle >= HIDE_ANGLE) expect(layout.fade[i]).toBe(0);
			});
			expect(centre).toBeDefined();
			expect(layout.kind).toBe('globe');
			expect(layout.width).toBe(GLOBE_FRAMES[size].width);
		}
	});

	it('keeps visible dots apart and on the disc at every rotation, dragging or settled', () => {
		const layouter = new GlobeLayouter();
		const size: GlobeSize = 'compact';
		for (const zoom of [1, 2]) {
			layouter.reset();
			let rot = rotationFor(-30, 35);
			for (let step = 0; step < 14; step++) {
				// A drag is a run of small turns: every frame starts from the one before.
				rot = turnBy(rot, 9, step % 2 ? -3 : 3);
				const layout = layouter.layout(cities, { rot, zoom, size }, step === 13);
				const shown = cities.filter((c) => layout.visible[c.id]);
				expect(shown.length).toBeGreaterThan(5);
				let closest = Infinity;
				for (let i = 0; i < shown.length; i++) {
					for (let j = i + 1; j < shown.length; j++) {
						const a = layout.points[shown[i].id];
						const b = layout.points[shown[j].id];
						closest = Math.min(closest, Math.hypot(a.x - b.x, a.y - b.y));
					}
				}
				// While dragging the warm start only has a few passes, so a little slack.
				expect(closest, `step ${step} zoom ${zoom}`).toBeGreaterThanOrEqual(MIN_SEPARATION * (step === 13 ? 0.9 : 0.6));
				const frame = GLOBE_FRAMES[size];
				for (const c of shown) {
					const p = layout.points[c.id];
					expect(Math.hypot(p.x - frame.width / 2, p.y - frame.height / 2)).toBeLessThanOrEqual(frame.radius * zoom * 1.5);
				}
			}
		}
	});

	it('moves dots a little between frames while dragging (warm start, no jitter)', () => {
		const layouter = new GlobeLayouter();
		const size: GlobeSize = 'wide';
		const a = layouter.layout(cities, { rot: rotationFor(20, 30), zoom: 1, size }, true);
		const b = layouter.layout(cities, { rot: turnBy(rotationFor(20, 30), 1, 0), zoom: 1, size });
		const shiftOf = (layout: typeof a, i: number) => ({
			x: layout.points[i].x - layout.origins[i].x,
			y: layout.points[i].y - layout.origins[i].y
		});
		const europe = cities.filter((c) => a.visible[c.id] && angleFromCentre(rotationFor(20, 30), c.lon, c.lat) < 40);
		expect(europe.length).toBeGreaterThan(5);
		for (const c of europe) {
			const s1 = shiftOf(a, c.id);
			const s2 = shiftOf(b, c.id);
			expect(Math.hypot(s1.x - s2.x, s1.y - s2.y), c.name).toBeLessThan(8);
		}
	});

	it('starts and ends every route on the displaced dots, as one connected line', () => {
		const layouter = new GlobeLayouter();
		const rot = rotationFor(15, 35);
		const layout = layouter.layout(cities, { rot, zoom: 1, size: 'wide' }, true);
		const checked: string[] = [];
		for (const c of cities) {
			for (const o of c.adjacent) {
				if (o < c.id || !layout.visible[c.id] || !layout.visible[o]) continue;
				const samples = layout.globe!.routeSamples(c.id, o);
				const first = samples[0];
				const last = samples[samples.length - 1];
				expect(first.x).toBeCloseTo(layout.points[c.id].x, 3);
				expect(first.y).toBeCloseTo(layout.points[c.id].y, 3);
				expect(last.x).toBeCloseTo(layout.points[o].x, 3);
				expect(last.y).toBeCloseTo(layout.points[o].y, 3);
				expect(first.offset).toBe(0);
				expect(last.offset).toBe(1);
				const offsets = samples.map((s) => s.offset);
				expect([...offsets].sort((x, y) => x - y)).toEqual(offsets);
				expect(layout.globe!.routePath(c.id, o)).toMatch(/^M/);
				checked.push(`${c.name}-${cities[o].name}`);
			}
		}
		expect(checked.length).toBeGreaterThan(15);
	});

	it('routes the Pacific wrap pairs directly across the Pacific', () => {
		const layouter = new GlobeLayouter();
		const rot = rotationFor(-175, 0);
		const layout = layouter.layout(cities, { rot, zoom: 1, size: 'wide' }, true);
		for (const [a, b] of [
			['Los Angeles', 'Sydney'],
			['San Francisco', 'Tokyo'],
			['San Francisco', 'Manila']
		]) {
			const from = city(a);
			const to = city(b);
			expect(layout.visible[from.id] && layout.visible[to.id], `${a}/${b} visible`).toBe(true);
			const samples = layout.globe!.routeSamples(from.id, to.id);
			expect(samples.every((s) => !s.hidden)).toBe(true);
			const length = samples.slice(1).reduce((n, s, i) => n + Math.hypot(s.x - samples[i].x, s.y - samples[i].y), 0);
			// One continuous arc over the near side, not a run along the whole map.
			expect(length).toBeLessThan(2 * GLOBE_FRAMES.wide.radius);
			const edge = layout.edges.find((e) => e.a === Math.min(from.id, to.id) && e.b === Math.max(from.id, to.id))!;
			expect(edge.wrap).toBe(false);
			expect(edge.path!.match(/M/g)).toHaveLength(1);
		}
	});

	it('flags the far part of a route and leaves hidden cities without a label box', () => {
		const layouter = new GlobeLayouter();
		const rot = rotationFor(2, 48);
		const layout = layouter.layout(cities, { rot, zoom: 1, size: 'wide' }, true);
		const sydney = city('Sydney');
		expect(layout.visible[sydney.id]).toBe(false);
		expect(layout.labels[sydney.id].hidden).toBe(true);
		const samples = layout.globe!.routeSamples(city('Paris').id, city('Madrid').id);
		expect(samples.every((s) => !s.hidden)).toBe(true);
		const far = layout.globe!.routeSamples(sydney.id, city('Jakarta').id);
		expect(far.every((s) => s.hidden)).toBe(true);
		expect(layout.globe!.routePath(sydney.id, city('Jakarta').id)).toBe('');
	});

	it('puts every visible label inside the frame and clear of the other dots', () => {
		const layouter = new GlobeLayouter();
		const size: GlobeSize = 'wide';
		const frame = GLOBE_FRAMES[size];
		for (const rot of ROTATIONS) {
			const layout = layouter.layout(cities, { rot, zoom: 1, size }, true);
			for (const c of cities) {
				if (!layout.visible[c.id]) {
					expect(layout.labels[c.id].hidden).toBe(true);
					continue;
				}
				const l = layout.labels[c.id];
				expect(l.hidden).toBeFalsy();
				expect(l.left).toBeGreaterThanOrEqual(0);
				expect(l.left + l.width).toBeLessThanOrEqual(frame.width);
				expect(l.top).toBeGreaterThanOrEqual(0);
				expect(l.top + l.height).toBeLessThanOrEqual(frame.height);
			}
		}
	});

	it('makes land and graticule paths for the rotation, without bad numbers', () => {
		const layouter = new GlobeLayouter();
		for (const rot of [rotationFor(0, 0), rotationFor(170, 60), rotationFor(-170, -60), rotationFor(0, 85)]) {
			const { globe } = layouter.layout(cities, { rot, zoom: 1.5, size: 'compact' });
			for (const path of [globe!.landPath(), globe!.graticulePath()]) {
				expect(path.length).toBeGreaterThan(10);
				expect(path).not.toMatch(/NaN|Infinity/);
			}
			expect(globe!.radius).toBeCloseTo(GLOBE_FRAMES.compact.radius * 1.5);
		}
	});

	it('rebuilds from scratch for a new city list or frame size', () => {
		const layouter = new GlobeLayouter();
		const rot = rotationFor(0, 30);
		const a = layouter.layout(cities, { rot, zoom: 1, size: 'compact' });
		const b = layouter.layout(cities, { rot, zoom: 1, size: 'wide' });
		expect(b.width).not.toBe(a.width);
		const c = layouter.layout([...cities], { rot, zoom: 1, size: 'wide' });
		expect(c.points).toHaveLength(48);
	});
});
