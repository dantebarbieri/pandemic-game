// Shared shapes for the map layouts (flat projections and the globe).

import type { CityId } from '#lib/play/types.ts';
import type { ProjectionId } from './ids';

export interface Point {
	x: number;
	y: number;
}

/** A quadratic Bézier: endpoints `a` and `b`, control point `c`. */
export interface Quad {
	a: Point;
	c: Point;
	b: Point;
}

/** A point along a route with its progress. Samples on the far side of the globe are `hidden`. */
export interface PathSample extends Point {
	/** Progress along the whole route, 0..1. */
	offset: number;
	hidden?: boolean;
}

export interface Bounds {
	minX: number;
	minY: number;
	maxX: number;
	maxY: number;
}

export interface EdgeLine {
	a: CityId;
	b: CityId;
	/** True when the edge leaves one side of the map and re-enters on the other. */
	wrap: boolean;
	/** One segment, or two for a wrapping edge (east part first, then west part). Empty on the globe. */
	segments: [Point, Point][];
	/** The drawn route on a flat map: one gentle curve per segment. Empty on the globe. */
	curves: Quad[];
	/** The drawn route as an SVG path; only set on the globe, where routes are great circles. */
	path?: string;
}

export interface LabelBox {
	x: number;
	y: number;
	anchor: 'start' | 'middle' | 'end';
	/** Font size in map units. */
	font: number;
	/** True when this label overlaps another label or a city dot at its best position. */
	clash: boolean;
	/** True when the city is on the far side of the globe and has no label. */
	hidden?: boolean;
	/** Bounding box used for collision checks. */
	left: number;
	top: number;
	width: number;
	height: number;
}

/** Routes along great circles, projected for the current globe rotation. */
export interface GlobeRoutes {
	/** Dots and rim of the sphere in map units. */
	cx: number;
	cy: number;
	radius: number;
	/** Samples along the great circle between two cities, with dot displacement blended in. */
	routeSamples(from: CityId, to: CityId): PathSample[];
	/** The visible part of that route as an SVG path (empty when none of it is visible). */
	routePath(from: CityId, to: CityId): string;
	landPath(): string;
	graticulePath(): string;
}

export interface MapLayout {
	kind: ProjectionId;
	width: number;
	height: number;
	/** Where each city dot is drawn, after relaxation. */
	points: Point[];
	/** Where each city truly projects, before relaxation. */
	origins: Point[];
	/** False for cities on the far side of the globe. */
	visible: boolean[];
	/** 1 for a fully visible city, falling to 0 towards the globe's limb. */
	fade: number[];
	edges: EdgeLine[];
	labels: LabelBox[];
	/** Where infection cards fly in from. */
	deck: Point;
	globe?: GlobeRoutes;
}
