import { describe, expect, it } from 'vitest';
import { isMotionPref, resolveReduced } from '../motion-pref';

describe('motion preference', () => {
	it('lets an explicit choice win over the system setting', () => {
		expect(resolveReduced('reduced', false)).toBe(true);
		expect(resolveReduced('full', true)).toBe(false);
	});

	it('follows the system setting in auto mode', () => {
		expect(resolveReduced('auto', true)).toBe(true);
		expect(resolveReduced('auto', false)).toBe(false);
	});

	it('validates stored values', () => {
		expect(isMotionPref('auto')).toBe(true);
		expect(isMotionPref('fast')).toBe(false);
		expect(isMotionPref(null)).toBe(false);
	});
});
