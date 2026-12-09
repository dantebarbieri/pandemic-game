// The three flat map frames. Each one owns its pixel mapping, the sphere outline (Equal Earth),
// the graticule and the land path, all produced with d3-geo so antimeridian cutting is correct.

import {
	geoEqualEarth,
	geoEquirectangular,
	geoGraticule,
	geoMercator,
	geoPath,
	type GeoPermissibleObjects,
	type GeoProjection
} from 'd3-geo';
import type { Bounds, Point } from './types';
import { landShape } from './land';
import type { ProjectionId } from './ids';

export type FlatProjectionId = Exclude<ProjectionId, 'globe'>;

export const LON_MIN = -135;
export const LON_MAX = 165;
export const LAT_MAX = 66;
export const LAT_MIN = -42;
export const PAD = 34;
export const PPD = 5.2;

/** Classic frame size; also the size the effect timings are tuned for. */
export const MAP_WIDTH = Math.round((LON_MAX - LON_MIN) * PPD + PAD * 2);
export const MAP_HEIGHT = Math.round((LAT_MAX - LAT_MIN) * PPD + PAD * 2);

const DEG = Math.PI / 180;
/** Pixels per radian of the classic map. */
const K = PPD / DEG;
/** The meridian in the middle of every flat map, so the seam falls in the Pacific. */
const CENTRE_LON = (LON_MIN + LON_MAX) / 2;
const MERCATOR_LAT_MIN = -40;
const EQUAL_EARTH_WIDTH = 1800;

interface LatLon {
	lat: number;
	lon: number;
}

export interface WrapEnds {
	/** Where a route leaving the eastern city meets the right edge of the frame. */
	right: Point;
	/** Where the route continues from the left edge towards the western city. */
	left: Point;
}

export interface FlatFrame {
	id: FlatProjectionId;
	width: number;
	height: number;
	/** The area dots may sit in. */
	bounds: Bounds;
	project(lat: number, lon: number): Point;
	/** Frame-edge crossing points of a route that goes around the back of the map. */
	wrapEnds(east: LatLon, west: LatLon, pe: Point, pw: Point): WrapEnds;
	landPath(): string;
	graticulePath(): string;
	/** The outline of the whole sphere; only maps that show it (Equal Earth) have one. */
	outlinePath(): string | null;
}

/** Latitude where the great circle from `east` to `west` (going east) crosses `lon`. */
export function greatCircleLatitude(east: LatLon, west: LatLon, lon: number): number {
	const l1 = east.lon;
	const l2 = west.lon + 360;
	const l = lon < l1 ? lon + 360 : lon;
	const span = Math.sin((l2 - l1) * DEG);
	const t1 = Math.tan(east.lat * DEG);
	const t2 = Math.tan(west.lat * DEG);
	return Math.atan((t1 * Math.sin((l2 - l) * DEG) + t2 * Math.sin((l - l1) * DEG)) / span) / DEG;
}

function memo<T>(make: () => T): () => T {
	let value: T | undefined;
	return () => (value ??= make());
}

function pathOf(projection: GeoProjection, object: GeoPermissibleObjects): string {
	return geoPath(projection).digits(1)(object) ?? '';
}

const GRATICULE = geoGraticule().step([30, 30])();
const SPHERE = { type: 'Sphere' } as const;

function framed(projection: GeoProjection, width: number, height: number): GeoProjection {
	return projection.clipExtent([
		[-4, -4],
		[width + 4, height + 4]
	]);
}

function classic(): FlatFrame {
	const width = MAP_WIDTH;
	const height = MAP_HEIGHT;
	const project = (lat: number, lon: number): Point => ({
		x: PAD + (lon - LON_MIN) * PPD,
		y: PAD + (LAT_MAX - lat) * PPD
	});
	const projection = memo(() =>
		framed(geoEquirectangular().scale(K).translate([PAD - LON_MIN * PPD, PAD + LAT_MAX * PPD]), width, height)
	);
	return {
		id: 'classic',
		width,
		height,
		bounds: { minX: PAD / 2, minY: PAD / 2, maxX: width - PAD / 2, maxY: height - PAD / 2 },
		project,
		wrapEnds(_east, _west, pe, pw) {
			// The straight line between the two dots, which is what the classic map has always drawn.
			const t = (width - pe.x) / (pw.x + 360 * PPD - pe.x);
			const y = pe.y + t * (pw.y - pe.y);
			return { right: { x: width, y }, left: { x: 0, y } };
		},
		landPath: memo(() => pathOf(projection(), landShape())),
		graticulePath: memo(() => pathOf(projection(), GRATICULE)),
		outlinePath: () => null
	};
}

function mercator(): FlatFrame {
	const width = MAP_WIDTH;
	const yUnits = (lat: number) => Math.log(Math.tan(Math.PI / 4 + (lat * DEG) / 2));
	const ty = PAD + K * yUnits(LAT_MAX);
	const height = Math.round(ty - K * yUnits(MERCATOR_LAT_MIN) + PAD);
	const project = (lat: number, lon: number): Point => ({
		x: width / 2 + (lon - CENTRE_LON) * PPD,
		y: ty - K * yUnits(lat)
	});
	const projection = memo(() =>
		framed(geoMercator().rotate([-CENTRE_LON, 0]).scale(K).translate([width / 2, ty]), width, height)
	);
	const leftLon = CENTRE_LON - width / 2 / PPD;
	const rightLon = CENTRE_LON + width / 2 / PPD;
	return {
		id: 'mercator',
		width,
		height,
		bounds: { minX: PAD / 2, minY: PAD / 2, maxX: width - PAD / 2, maxY: height - PAD / 2 },
		project,
		wrapEnds(east, west) {
			return {
				right: { x: width, y: project(greatCircleLatitude(east, west, rightLon), rightLon).y },
				left: { x: 0, y: project(greatCircleLatitude(east, west, leftLon), leftLon).y }
			};
		},
		landPath: memo(() => pathOf(projection(), landShape())),
		graticulePath: memo(() => pathOf(projection(), GRATICULE)),
		outlinePath: () => null
	};
}

function equalEarth(): FlatFrame {
	const width = EQUAL_EARTH_WIDTH;
	const fitted = geoEqualEarth().rotate([-CENTRE_LON, 0]);
	fitted.fitWidth(width - PAD * 2, SPHERE);
	const [[x0, y0], [x1, y1]] = geoPath(fitted).bounds(SPHERE);
	const [tx, ty] = fitted.translate();
	const projection = fitted.translate([tx + PAD - x0, ty + PAD - y0]);
	const height = Math.ceil(y1 - y0 + PAD * 2);
	const project = (lat: number, lon: number): Point => {
		const p = projection([lon, lat]);
		return p ? { x: p[0], y: p[1] } : { x: width / 2, y: height / 2 };
	};
	const seam = CENTRE_LON + 180;
	return {
		id: 'equal-earth',
		width,
		height,
		bounds: { minX: PAD / 2, minY: PAD / 2, maxX: width - PAD / 2, maxY: height - PAD / 2 },
		project,
		wrapEnds(east, west) {
			const lat = greatCircleLatitude(east, west, seam);
			// Just either side of the seam meridian: the right and left rim of the sphere.
			return { right: project(lat, seam - 1e-6 - 360), left: project(lat, seam + 1e-6 - 360) };
		},
		landPath: memo(() => pathOf(projection, landShape())),
		graticulePath: memo(() => pathOf(projection, GRATICULE)),
		outlinePath: memo(() => pathOf(projection, SPHERE))
	};
}

const frames = new Map<FlatProjectionId, FlatFrame>();

export function flatFrame(id: FlatProjectionId): FlatFrame {
	let frame = frames.get(id);
	if (!frame) {
		frame = id === 'classic' ? classic() : id === 'mercator' ? mercator() : equalEarth();
		frames.set(id, frame);
	}
	return frame;
}

export const CLASSIC_FRAME = flatFrame('classic');
