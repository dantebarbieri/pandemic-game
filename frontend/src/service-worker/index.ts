/// <reference types="@sveltejs/kit" />

// App-shell service worker: precaches the build output so the app (and the WebAssembly rules
// engine) starts offline. It never touches `/api`, WebSocket upgrades or non-GET requests, so
// online rooms are always live and nothing is queued or replayed from a cache.

import { self as sw } from '$app/service-worker';
import { version } from '$app/env';
import { assets, immutable } from '$app/manifest';
import { BASE } from '../lib/paths';
import {
	cacheName,
	isUsableNavigation,
	precacheList,
	routeFor,
	SHELL_URL,
	staleCaches
} from '../lib/pwa/sw-routing';

/** Manifest paths are relative to the base path. */
const absolute = (path: string) => `${BASE}/${path}`;

const CACHE = cacheName(version);
const PRECACHE = precacheList(
	immutable.map((a) => absolute(a.path)),
	assets.map((a) => absolute(a.path))
);
const PRECACHED = new Set(PRECACHE);
/** Past this long without an answer a page load gives up on the network and uses the shell. */
const NAVIGATION_TIMEOUT_MS = 5000;

sw.addEventListener('install', (event) => {
	// No skipWaiting() here: a new version waits until the page asks for it, so an update never
	// swaps code out from under a game in progress.
	event.waitUntil(
		caches
			.open(CACHE)
			.then((cache) => cache.addAll(PRECACHE.map((url) => new Request(url, { cache: 'reload' }))))
	);
});

sw.addEventListener('activate', (event) => {
	event.waitUntil(
		(async () => {
			for (const key of staleCaches(await caches.keys(), CACHE)) await caches.delete(key);
			await sw.clients.claim();
		})()
	);
});

sw.addEventListener('message', (event) => {
	if (event.data && (event.data as { type?: unknown }).type === 'SKIP_WAITING') void sw.skipWaiting();
});

function withTimeout<T>(promise: Promise<T>, ms: number): Promise<T> {
	return new Promise((resolve, reject) => {
		const timer = setTimeout(() => reject(new Error('timeout')), ms);
		promise.then(
			(v) => {
				clearTimeout(timer);
				resolve(v);
			},
			(e: unknown) => {
				clearTimeout(timer);
				reject(e);
			}
		);
	});
}

async function navigate(request: Request): Promise<Response> {
	try {
		const res = await withTimeout(fetch(request), NAVIGATION_TIMEOUT_MS);
		if (isUsableNavigation(res.status)) return res;
	} catch {
		// Offline, unreachable or too slow: fall through to the cached shell.
	}
	const cached = await (await caches.open(CACHE)).match(SHELL_URL);
	return cached ?? Response.error();
}

async function asset(request: Request): Promise<Response> {
	const cached = await (await caches.open(CACHE)).match(request);
	return cached ?? fetch(request);
}

sw.addEventListener('fetch', (event) => {
	const request = event.request;
	const route = routeFor(
		{
			method: request.method,
			url: request.url,
			mode: request.mode,
			upgrade: request.headers.get('upgrade')
		},
		sw.location.origin,
		PRECACHED
	);
	if (route === 'navigate') event.respondWith(navigate(request));
	else if (route === 'asset') event.respondWith(asset(request));
});
