// Pure decisions for the service worker, kept free of worker globals so they can be unit tested.

import { BASE } from '../paths.ts';

/** Prefix of every cache this app owns; the other games on the host keep theirs in the same place. */
export const CACHE_PREFIX = 'pandemic-shell-';

/** The SPA fallback page that every client-side route is served from. */
export const SHELL_URL = `${BASE}/index.html`;

/** Static files that are not worth keeping offline (the social preview is only for crawlers). */
const NOT_PRECACHED = new Set([`${BASE}/og.png`]);

export function cacheName(version: string): string {
	return `${CACHE_PREFIX}${version}`;
}

/** Everything fetched at install time: the shell, hashed build output and the small static files. */
export function precacheList(build: readonly string[], files: readonly string[]): string[] {
	const urls = new Set<string>([SHELL_URL, ...build, ...files.filter((f) => !NOT_PRECACHED.has(f))]);
	return [...urls];
}

/** Old caches of this app that should go once a new worker activates. */
export function staleCaches(keys: readonly string[], current: string): string[] {
	return keys.filter((k) => k.startsWith(CACHE_PREFIX) && k !== current);
}

/**
 * - `network`: never touched by the worker (API, shared replays, WebSocket upgrades, writes, other
 *   origins, the rest of the host, anything not precached). Room state must always be live, never a
 *   cached copy, and a shared link must stop working at once.
 * - `navigate`: a page load; network first, the cached shell when the network is unavailable.
 * - `asset`: a precached file; cache first.
 */
export type Route = 'network' | 'navigate' | 'asset';

export interface RequestFacts {
	method: string;
	url: string;
	mode: string;
	upgrade?: string | null;
}

export function routeFor(req: RequestFacts, origin: string, precached: ReadonlySet<string>): Route {
	if (req.method !== 'GET') return 'network';
	if ((req.upgrade ?? '').toLowerCase() === 'websocket') return 'network';
	let url: URL;
	try {
		url = new URL(req.url);
	} catch {
		return 'network';
	}
	if (url.origin !== origin) return 'network';
	if (!url.pathname.startsWith(`${BASE}/`)) return 'network';
	if (url.pathname === `${BASE}/api` || url.pathname.startsWith(`${BASE}/api/`)) return 'network';
	if (url.pathname.startsWith(`${BASE}/shared/`)) return 'network';
	if (req.mode === 'navigate') return 'navigate';
	return precached.has(url.pathname) ? 'asset' : 'network';
}

/** A shell served by a broken upstream (proxy error pages) must not replace the cached one. */
export function isUsableNavigation(status: number): boolean {
	return status >= 200 && status < 500;
}
