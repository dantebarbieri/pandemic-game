// Rotation by quaternions, so a drag can "grab the point under the finger" on the globe.
//
// Adapted from the versor helpers used with d3-geo (Mike Bostock's "versor dragging", ISC license),
// as already used in the author's own attacks viewer. Only the pieces the globe needs are kept,
// as small pure functions.

export type Quaternion = [number, number, number, number];
export type Vec3 = [number, number, number];

const RADIANS = Math.PI / 180;
const DEGREES = 180 / Math.PI;

const clamp1 = (value: number) => Math.max(-1, Math.min(1, value));

/** The unit quaternion for Euler angles `[lambda, phi, gamma]` in degrees (d3's rotate order). */
export function fromAngles([lambda, phi, gamma]: readonly number[]): Quaternion {
	const l = (lambda / 2) * RADIANS;
	const p = (phi / 2) * RADIANS;
	const g = (gamma / 2) * RADIANS;
	const [sl, cl, sp, cp, sg, cg] = [Math.sin(l), Math.cos(l), Math.sin(p), Math.cos(p), Math.sin(g), Math.cos(g)];
	return [
		cl * cp * cg + sl * sp * sg,
		sl * cp * cg - cl * sp * sg,
		cl * sp * cg + sl * cp * sg,
		cl * cp * sg - sl * sp * cg
	];
}

/** Euler angles `[lambda, phi, gamma]` in degrees for a unit quaternion. */
export function toAngles(q: Quaternion): [number, number, number] {
	return [
		Math.atan2(2 * (q[0] * q[1] + q[2] * q[3]), 1 - 2 * (q[1] * q[1] + q[2] * q[2])) * DEGREES,
		Math.asin(clamp1(2 * (q[0] * q[2] - q[3] * q[1]))) * DEGREES,
		Math.atan2(2 * (q[0] * q[3] + q[1] * q[2]), 1 - 2 * (q[2] * q[2] + q[3] * q[3])) * DEGREES
	];
}

/** Cartesian `[x, y, z]` for a `[lon, lat]` position in degrees. */
export function cartesian([lon, lat]: readonly number[]): Vec3 {
	const l = lon * RADIANS;
	const p = lat * RADIANS;
	const cp = Math.cos(p);
	return [cp * Math.cos(l), cp * Math.sin(l), Math.sin(p)];
}

/** The quaternion that turns direction `from` onto direction `to` the short way. */
export function delta(from: Vec3, to: Vec3): Quaternion {
	const w: Vec3 = [
		from[1] * to[2] - from[2] * to[1],
		from[2] * to[0] - from[0] * to[2],
		from[0] * to[1] - from[1] * to[0]
	];
	const length = Math.sqrt(w[0] * w[0] + w[1] * w[1] + w[2] * w[2]);
	if (!length) return [1, 0, 0, 0];
	const t = Math.acos(clamp1(from[0] * to[0] + from[1] * to[1] + from[2] * to[2])) / 2;
	const s = Math.sin(t);
	return [Math.cos(t), (w[2] / length) * s, (-w[1] / length) * s, (w[0] / length) * s];
}

export function multiply(a: Quaternion, b: Quaternion): Quaternion {
	return [
		a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
		a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
		a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
		a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0]
	];
}
