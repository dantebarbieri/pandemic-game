// The globe: an orthographic projection that turns, with routes drawn as great circles. Everything
// here is plain TypeScript (no Svelte) so the maths and the layout can be tested on their own.

import { geoDistance, geoGraticule, geoInterpolate, geoOrthographic, geoPath, geoRotation, type GeoProjection } from 'd3-geo';
import type { CityId, MapCity } from '#lib/play/types.ts';
import { MIN_SEPARATION, placeLabels, relax } from '#lib/game/map.ts';
import { landShape } from './land';
import type { Bounds, EdgeLine, GlobeRoutes, MapLayout, PathSample, Point } from './types';
import { cartesian, delta, fromAngles, multiply, toAngles } from './versor';

/** d3's rotation angles `[lambda, phi, gamma]` in degrees: the view centre is `[-lambda, -phi]`. */
export type Rotation = [number, number, number];

export interface GlobeFrame {
	width: number;
	height: number;
	/** Sphere radius at zoom 1, in map units. */
	radius: number;
}

export const GLOBE_FRAMES = {
	compact: { width: 640, height: 720, radius: 300 },
	wide: { width: 1300, height: 980, radius: 450 }
} as const satisfies Record<string, GlobeFrame>;

export type GlobeSize = keyof typeof GLOBE_FRAMES;

export const ZOOM_MIN = 1;
export const ZOOM_MAX = 3;
export const MAX_LATITUDE = 85;
/** A city further than this from the view centre is on the far side and not drawn. */
export const HIDE_ANGLE = 86;
/** Between this angle and `HIDE_ANGLE` a city fades out towards the limb. */
export const FADE_ANGLE = 72;

const DEG = Math.PI / 180;
const HORIZON = 90 - 1e-3;

export const wrapLongitude = (degrees: number): number => ((((degrees + 180) % 360) + 360) % 360) - 180;

export const clampZoom = (zoom: number): number => Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, zoom));

const clampLatitude = (lat: number): number => Math.min(MAX_LATITUDE, Math.max(-MAX_LATITUDE, lat));

/** The rotation that puts `[lon, lat]` in the middle of the globe with north up. */
export function rotationFor(lon: number, lat: number): Rotation {
	return [-wrapLongitude(lon), -clampLatitude(lat), 0];
}

/** The `[lon, lat]` in the middle of the globe (correct for a rolled view too). */
export function centreOf(rot: Rotation): [number, number] {
	const at = geoRotation(rot).invert([0, 0]);
	return [wrapLongitude(at[0]), at[1]];
}

/** The same centre with north up and the pole latitude kept in range: where a drag settles. */
export function levelled(rot: Rotation): Rotation {
	const [lon, lat] = centreOf(rot);
	return rotationFor(lon, lat);
}

/** Turn the view by whole degrees east/north (the keyboard). Always ends north-up. */
export function turnBy(rot: Rotation, east: number, north: number): Rotation {
	const [lon, lat] = centreOf(rot);
	return rotationFor(lon + east, lat + north);
}

/** How far a position is from the middle of the globe, in degrees. */
export function angleFromCentre(rot: Rotation, lon: number, lat: number): number {
	return geoDistance(centreOf(rot), [lon, lat]) / DEG;
}

/** The view to turn to so `[lon, lat]` is in the middle, or null while it is already within `threshold` degrees. */
export function turnTarget(rot: Rotation, lon: number, lat: number, threshold = 50): Rotation | null {
	return angleFromCentre(rot, lon, lat) > threshold ? rotationFor(lon, lat) : null;
}

/** The point half way along the great circle between two positions, or the second one when they are far apart. */
export function framingPoint(a: [number, number], b: [number, number], limit = 100): [number, number] {
	return geoDistance(a, b) / DEG < limit ? (geoInterpolate(a, b)(0.5) as [number, number]) : b;
}

export function globeProjection(rot: Rotation, size: GlobeSize, zoom: number): GeoProjection {
	const frame = GLOBE_FRAMES[size];
	return geoOrthographic()
		.scale(frame.radius * clampZoom(zoom))
		.translate([frame.width / 2, frame.height / 2])
		.rotate(rot)
		.clipAngle(90);
}

/**
 * The rotation after dragging the point under pixel `from` to pixel `to` of the same frame, so the
 * grabbed spot follows the finger. Pixels outside the sphere count as its rim.
 */
export function dragRotation(rot: Rotation, from: Point, to: Point, size: GlobeSize, zoom: number): Rotation {
	const projection = globeProjection(rot, size, zoom);
	const grab = (pixel: Point): [number, number] | null => {
		const frame = GLOBE_FRAMES[size];
		const r = frame.radius * clampZoom(zoom) * 0.999;
		const dx = pixel.x - frame.width / 2;
		const dy = pixel.y - frame.height / 2;
		const d = Math.hypot(dx, dy);
		const k = d > r ? r / d : 1;
		const at = projection.invert?.([frame.width / 2 + dx * k, frame.height / 2 + dy * k]);
		return at && at.every(Number.isFinite) ? [at[0], at[1]] : null;
	};
	const a = grab(from);
	const b = grab(to);
	if (!a || !b) return rot;
	const next = toAngles(multiply(fromAngles(rot), delta(cartesian(a), cartesian(b))));
	return next.every(Number.isFinite) ? next : rot;
}

/** A turn between two views with north kept up: longitude takes the short way round and roll unwinds. */
export function turnPath(from: Rotation, to: Rotation): { angle: number; at: (t: number) => Rotation } {
	const spin = wrapLongitude(to[0] - from[0]);
	const unroll = wrapLongitude((to[2] ?? 0) - (from[2] ?? 0));
	const angle = geoDistance(centreOf(from), centreOf(to)) / DEG;
	return {
		angle,
		at: (t) => [from[0] + spin * t, from[1] + (to[1] - from[1]) * t, (from[2] ?? 0) + unroll * t]
	};
}

/** How long a turn of `angle` degrees takes; nothing at all when motion is reduced. */
export function turnDuration(angle: number, reduced: boolean): number {
	return reduced ? 0 : Math.round(Math.min(900, Math.max(300, 280 + angle * 6)));
}

const easeInOut = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2);

export interface TurnerClock {
	now(): number;
	request(callback: () => void): number;
	cancel(id: number): void;
}

const browserClock: TurnerClock = {
	now: () => performance.now(),
	request: (callback) => requestAnimationFrame(callback),
	cancel: (id) => cancelAnimationFrame(id)
};

/** Plays one turn at a time. A zero duration applies the target at once, with no frames in between. */
export class Turner {
	#clock: TurnerClock;
	#id: number | null = null;

	constructor(clock: TurnerClock = browserClock) {
		this.#clock = clock;
	}

	get running(): boolean {
		return this.#id !== null;
	}

	cancel() {
		if (this.#id !== null) this.#clock.cancel(this.#id);
		this.#id = null;
	}

	turn(from: Rotation, to: Rotation, duration: number, onFrame: (rot: Rotation) => void, onDone?: () => void) {
		this.cancel();
		if (duration <= 0) {
			onFrame(to);
			onDone?.();
			return;
		}
		const path = turnPath(from, to);
		const start = this.#clock.now();
		const step = () => {
			const t = Math.min(1, (this.#clock.now() - start) / duration);
			onFrame(t >= 1 ? to : path.at(easeInOut(t)));
			if (t >= 1) {
				this.#id = null;
				onDone?.();
			} else {
				this.#id = this.#clock.request(step);
			}
		};
		this.#id = this.#clock.request(step);
	}
}

export interface GlobeParams {
	rot: Rotation;
	zoom: number;
	size: GlobeSize;
}

const memo = <T>(make: () => T): (() => T) => {
	let value: T | undefined;
	return () => (value ??= make());
};

const GRATICULE = geoGraticule().step([30, 30])();

const f1 = (n: number) => Math.round(n * 10) / 10;

/** Arc length steps: about one every 3 degrees. */
const arcSteps = (angleDegrees: number, perStep: number) => Math.min(60, Math.max(4, Math.ceil(angleDegrees / perStep)));

/**
 * Lays the cities out on the globe for one rotation. Keeps the previous displacement of the dots
 * so that dragging moves them smoothly instead of re-solving from scratch every frame.
 */
export class GlobeLayouter {
	#cities: readonly MapCity[] | null = null;
	#size: GlobeSize | null = null;
	#displacement: Point[] | null = null;
	#arcs = new Map<string, { interpolate: (t: number) => [number, number]; angle: number }>();

	/** Forget the carried-over displacement (a new set of cities or a new frame size). */
	reset() {
		this.#displacement = null;
		this.#arcs.clear();
	}

	/** `settle` spends more iterations, for the frame after a drag or turn ends. */
	layout(cities: readonly MapCity[], { rot, zoom, size }: GlobeParams, settle = false): MapLayout {
		if (this.#cities !== cities || this.#size !== size) {
			this.reset();
			this.#cities = cities;
			this.#size = size;
		}
		const frame = GLOBE_FRAMES[size];
		const scale = frame.radius * clampZoom(zoom);
		const projection = globeProjection(rot, size, zoom);
		const centre = centreOf(rot);
		const cx = frame.width / 2;
		const cy = frame.height / 2;

		const visible: boolean[] = [];
		const fade: number[] = [];
		const origins: Point[] = [];
		for (const c of cities) {
			const angle = geoDistance(centre, [c.lon, c.lat]) / DEG;
			visible.push(angle < HIDE_ANGLE);
			fade.push(Math.min(1, Math.max(0, (HIDE_ANGLE - angle) / (HIDE_ANGLE - FADE_ANGLE))));
			const p = projection([c.lon, c.lat]);
			origins.push(p ? { x: p[0], y: p[1] } : { x: cx, y: cy });
		}

		const previous = this.#displacement;
		const start = previous?.length === origins.length
			? origins.map((o, i) => (visible[i] ? { x: o.x + previous[i].x, y: o.y + previous[i].y } : o))
			: undefined;
		const bounds: Bounds = { minX: cx - scale, minY: cy - scale, maxX: cx + scale, maxY: cy + scale };
		const points = relax(origins, {
			bounds,
			active: visible,
			start,
			minDistance: MIN_SEPARATION,
			iterations: start ? (settle ? 60 : 8) : 120
		});
		const shift = points.map((p, i) => ({ x: p.x - origins[i].x, y: p.y - origins[i].y }));
		this.#displacement = shift;

		const arc = (from: CityId, to: CityId) => {
			const key = `${from}-${to}`;
			let known = this.#arcs.get(key);
			if (!known) {
				const a: [number, number] = [cities[from].lon, cities[from].lat];
				const b: [number, number] = [cities[to].lon, cities[to].lat];
				known = { interpolate: geoInterpolate(a, b) as (t: number) => [number, number], angle: geoDistance(a, b) / DEG };
				this.#arcs.set(key, known);
			}
			return known;
		};

		const at = (from: CityId, to: CityId, interpolate: (t: number) => [number, number], t: number) => {
			const ll = interpolate(t);
			const p = projection(ll) ?? [cx, cy];
			const a = shift[from];
			const b = shift[to];
			return {
				x: p[0] + a.x + (b.x - a.x) * t,
				y: p[1] + a.y + (b.y - a.y) * t,
				far: geoDistance(centre, ll) / DEG >= HORIZON
			};
		};

		/** The drawn runs of a route: the stretches on the near side, cut where they cross the limb. */
		const runs = (from: CityId, to: CityId): Point[][] => {
			const { interpolate, angle } = arc(from, to);
			const steps = arcSteps(angle, 3);
			const out: Point[][] = [];
			let run: Point[] = [];
			let before = at(from, to, interpolate, 0);
			if (!before.far) run.push(before);
			for (let k = 1; k <= steps; k++) {
				const now = at(from, to, interpolate, k / steps);
				if (before.far !== now.far) {
					let lo = (k - 1) / steps;
					let hi = k / steps;
					for (let i = 0; i < 9; i++) {
						const mid = (lo + hi) / 2;
						if (at(from, to, interpolate, mid).far === before.far) lo = mid;
						else hi = mid;
					}
					const edge = at(from, to, interpolate, now.far ? lo : hi);
					if (now.far) {
						run.push(edge);
						out.push(run);
						run = [];
					} else {
						run = [edge];
					}
				}
				if (!now.far) run.push(now);
				before = now;
			}
			if (run.length > 1) out.push(run);
			return out.filter((r) => r.length > 1);
		};

		const pathOf = (list: Point[][]) =>
			list.map((r) => 'M' + r.map((p) => `${f1(p.x)} ${f1(p.y)}`).join('L')).join('');

		const edges: EdgeLine[] = [];
		for (const city of cities) {
			for (const other of city.adjacent) {
				if (other < city.id) continue;
				edges.push({ a: city.id, b: other, wrap: false, segments: [], curves: [], path: pathOf(runs(city.id, other)) });
			}
		}

		const routes: GlobeRoutes = {
			cx,
			cy,
			radius: scale,
			routeSamples(from, to) {
				const { interpolate, angle } = arc(from, to);
				const steps = arcSteps(angle, 2);
				return Array.from({ length: steps + 1 }, (_, k): PathSample => {
					const p = at(from, to, interpolate, k / steps);
					return { x: p.x, y: p.y, offset: k / steps, hidden: p.far };
				});
			},
			routePath: (from, to) => pathOf(runs(from, to)),
			landPath: memo(() => geoPath(projection).digits(1)(landShape()) ?? ''),
			graticulePath: memo(() => geoPath(projection).digits(1)(GRATICULE) ?? '')
		};

		return {
			kind: 'globe',
			width: frame.width,
			height: frame.height,
			points,
			origins,
			visible,
			fade,
			edges,
			labels: placeLabels(cities, points, { width: frame.width, height: frame.height, visible }),
			deck: { x: 96, y: frame.height - 86 },
			globe: routes
		};
	}
}
