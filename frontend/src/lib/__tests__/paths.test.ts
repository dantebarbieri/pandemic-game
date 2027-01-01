import { readdirSync, readFileSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { ALL_GAMES_URL, BASE } from '../paths';

const SRC = fileURLToPath(new URL('../../', import.meta.url));

const sources = readdirSync(SRC, { recursive: true, withFileTypes: true })
	.filter((e) => e.isFile() && /\.(?:ts|svelte|html|css)$/.test(e.name) && !e.name.endsWith('.test.ts'))
	.map((e) => relative(SRC, join(e.parentPath, e.name)).split(sep).join('/'))
	.filter((file) => !file.startsWith('lib/pkg/'));

const read = (file: string) =>
	readFileSync(join(SRC, file), 'utf8').replace(/\/\*[\s\S]*?\*\/|<!--[\s\S]*?-->/g, '').replace(/(^|\s)\/\/.*$/gm, '$1');

/** Paths that ignore the base path: a quoted `/…`, an origin or host followed by `/…`, or a CSS `url(/…)`. */
function rootAbsolute(text: string): string[] {
	const found: string[] = [];
	for (const match of text.matchAll(/(["'`])\/(?![/*>%])[^"'`\n]*|\b(?:origin|host)\}\/[^"'`\s]*|url\(\/(?!\/)[^)]*\)/g)) {
		const before = text.slice(0, match.index);
		// `resolve` and `rpc` add the base, and route ids never include it.
		if (/\bresolve\(\s*$|\brpc<[^()]*>\([^()]*$|\broute(?: === |\.startsWith\()$/.test(before)) continue;
		found.push(match[0].replace(/^["'`]/, ''));
	}
	return found;
}

describe('base path', () => {
	it('is where the shared host serves this game', () => {
		expect(BASE).toBe('/pandemic');
		expect(ALL_GAMES_URL).toBe('/');
	});

	it('finds root-absolute paths however they are written', () => {
		for (const bad of [
			'<a href="/play">',
			"goto('/replay?from=local')",
			'goto(`/play/${code}`)',
			"fetch('/api/meta')",
			'`${window.location.origin}/play/${code}`',
			'`wss://${location.host}/api/rooms`',
			"page.url.pathname === '/play'",
			"path.startsWith('/play/')",
			'background: url(/icon.svg);',
			"register('/service-worker.js')"
		]) {
			expect(rootAbsolute(bad), bad).toHaveLength(1);
		}
		for (const good of ["goto(resolve('/rules'))", "rpc<Meta>('GET', '/api/meta')", "route === '/'", '`${BASE}/replay`']) {
			expect(rootAbsolute(good), good).toEqual([]);
		}
	});

	it('is in every link, request and address the app builds', () => {
		expect(sources.length).toBeGreaterThan(80);
		const found = sources.flatMap((file) => rootAbsolute(read(file)).map((path) => `${file}: ${path}`));
		// The game base, portal and accounts client endpoint.
		expect(found).toEqual(['lib/paths.ts: /pandemic', 'lib/paths.ts: /', 'lib/paths.ts: /v1/me/reviews/pandemic/']);
	});

	it('is in every address of the manifest', () => {
		const manifest = JSON.parse(readFileSync(join(SRC, '../static/manifest.webmanifest'), 'utf8')) as {
			id: string;
			start_url: string;
			scope: string;
			icons: { src: string }[];
			shortcuts: { url: string; icons: { src: string }[] }[];
		};
		expect([manifest.id, manifest.scope]).toEqual([`${BASE}/`, `${BASE}/`]);
		const urls = [
			manifest.start_url,
			...manifest.icons.map((icon) => icon.src),
			...manifest.shortcuts.flatMap((s) => [s.url, ...s.icons.map((icon) => icon.src)])
		];
		for (const url of urls) expect(url.startsWith(`${BASE}/`), url).toBe(true);
	});
});

describe('browser storage', () => {
	it('uses only names that start with the game, because every game on the host shares it', () => {
		const names = sources.flatMap((file) =>
			[
				...read(file).matchAll(/\b(?:[A-Z_]+_KEY|CACHE_PREFIX) = ["'`]([^"'`]*)/g),
				...read(file).matchAll(
					/\b(?:getItem|setItem|removeItem|caches\.open|locks\.request|BroadcastChannel|indexedDB\.open)\(\s*["'`]([^"'`]*)/g
				)
			].map((match) => match[1])
		);
		expect(names.length).toBeGreaterThan(8);
		for (const name of names) expect(name).toMatch(/^pandemic[:-]/);
	});

	it('never clears what the other games keep', () => {
		for (const file of sources) expect(read(file), file).not.toMatch(/(?:local|session)Storage\.clear\(/);
	});
});
