import { describe, expect, it } from 'vitest';
import { cartesian, delta, fromAngles, multiply, toAngles, type Vec3 } from '../versor';

const close = (a: readonly number[], b: readonly number[], digits = 6) =>
	a.forEach((v, i) => expect(v).toBeCloseTo(b[i], digits));

describe('versor', () => {
	it('converts lon/lat to unit vectors', () => {
		close(cartesian([0, 0]), [1, 0, 0]);
		close(cartesian([90, 0]), [0, 1, 0]);
		close(cartesian([0, 90]), [0, 0, 1]);
		const v = cartesian([-73.9, 40.7]);
		expect(Math.hypot(...v)).toBeCloseTo(1, 10);
	});

	it('round-trips Euler angles through a quaternion', () => {
		for (const angles of [
			[0, 0, 0],
			[30, -20, 0],
			[-120, 45, 10],
			[170, 80, -5]
		]) {
			close(toAngles(fromAngles(angles)), angles, 5);
		}
	});

	it('builds a turn that carries one direction onto another', () => {
		const from = cartesian([10, 20]);
		const to = cartesian([-60, 35]);
		const q = delta(from, to);
		expect(q.reduce((s, x) => s + x * x, 0)).toBeCloseTo(1, 10);
	});

	it('has no turn between equal or opposite-free identical directions', () => {
		const v: Vec3 = cartesian([40, 40]);
		expect(delta(v, v)).toEqual([1, 0, 0, 0]);
	});

	it('multiplies with the identity as a no-op', () => {
		const q = fromAngles([25, -40, 7]);
		close(multiply(q, [1, 0, 0, 0]), q, 10);
		close(multiply([1, 0, 0, 0], q), q, 10);
	});
});
