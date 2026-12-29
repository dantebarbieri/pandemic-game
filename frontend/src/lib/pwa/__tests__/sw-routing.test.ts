import { describe, expect, it } from 'vitest';
import {
	CACHE_PREFIX,
	cacheName,
	isUsableNavigation,
	precacheList,
	routeFor,
	staleCaches
} from '../sw-routing';

const ORIGIN = 'https://pandemic.example';
const PRE = new Set(['/_app/immutable/a.js', '/favicon.svg', '/index.html']);

const req = (url: string, extra: Partial<Parameters<typeof routeFor>[0]> = {}) => ({
	method: 'GET',
	url,
	mode: 'no-cors',
	...extra
});

describe('routeFor', () => {
	it('serves page loads through the shell route', () => {
		for (const p of ['/', '/play', '/play/ABCD', '/party/6f9619ff-8b86-4d01-b42d-00cf4fc964ff', '/rooms/ABCD', '/rules']) {
			expect(routeFor(req(ORIGIN + p, { mode: 'navigate' }), ORIGIN, PRE)).toBe('navigate');
		}
	});

	it('caches only precached same-origin assets', () => {
		expect(routeFor(req(`${ORIGIN}/_app/immutable/a.js`), ORIGIN, PRE)).toBe('asset');
		expect(routeFor(req(`${ORIGIN}/unknown.js`), ORIGIN, PRE)).toBe('network');
	});

	it('never touches the API, even for a navigation', () => {
		expect(routeFor(req(`${ORIGIN}/api/rooms`), ORIGIN, PRE)).toBe('network');
		expect(routeFor(req(`${ORIGIN}/api/rooms/X/ws`, { mode: 'navigate' }), ORIGIN, PRE)).toBe('network');
		expect(routeFor(req(`${ORIGIN}/api/party/x`, { method: 'POST' }), ORIGIN, PRE)).toBe('network');
		expect(routeFor(req(`${ORIGIN}/api`), ORIGIN, PRE)).toBe('network');
	});

	it('never touches writes, upgrades or other origins', () => {
		expect(routeFor(req(`${ORIGIN}/favicon.svg`, { method: 'POST' }), ORIGIN, PRE)).toBe('network');
		expect(routeFor(req(`${ORIGIN}/favicon.svg`, { upgrade: 'WebSocket' }), ORIGIN, PRE)).toBe('network');
		expect(routeFor(req('https://cdn.example/favicon.svg'), ORIGIN, PRE)).toBe('network');
		expect(routeFor(req('not a url'), ORIGIN, PRE)).toBe('network');
	});
});

describe('cache bookkeeping', () => {
	it('names caches by version and removes only older ones of this app', () => {
		const cur = cacheName('v2');
		expect(cur).toBe(`${CACHE_PREFIX}v2`);
		expect(staleCaches([cacheName('v1'), cur, 'other-app'], cur)).toEqual([cacheName('v1')]);
	});

	it('always precaches the shell once and skips the social preview image', () => {
		const list = precacheList(['/_app/a.js', '/index.html'], ['/favicon.svg', '/og.png']);
		expect(list.filter((u) => u === '/index.html')).toHaveLength(1);
		expect(list).toContain('/_app/a.js');
		expect(list).not.toContain('/og.png');
	});

	it('does not accept proxy error pages as the shell', () => {
		expect(isUsableNavigation(200)).toBe(true);
		expect(isUsableNavigation(404)).toBe(true);
		expect(isUsableNavigation(502)).toBe(false);
	});
});
