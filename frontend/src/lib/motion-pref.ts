/** `auto` follows the OS `prefers-reduced-motion` setting. */
export type MotionPref = 'auto' | 'full' | 'reduced';

export const MOTION_STORAGE_KEY = 'pandemic:motion';

export function isMotionPref(value: unknown): value is MotionPref {
	return value === 'auto' || value === 'full' || value === 'reduced';
}

export function resolveReduced(pref: MotionPref, systemReduced: boolean): boolean {
	if (pref === 'reduced') return true;
	if (pref === 'full') return false;
	return systemReduced;
}
