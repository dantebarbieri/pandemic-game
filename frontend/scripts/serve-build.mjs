// Static server for the PWA end-to-end tests: serves `build/` the way docker/nginx.conf does
// under /pandemic/ (SPA fallback, no-cache service worker and manifest, immutable /_app/) and answers /api with
// a 503 so a test can prove nothing from there is ever cached.
//
// GET /pandemic/__bump appends a comment to the service worker so the browser sees a new version, which
// lets a test exercise the "update available" prompt.
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(fileURLToPath(new URL('../build', import.meta.url)));
const BASE = '/pandemic';
const port = Number(process.env.PORT ?? 5184);

const TYPES = {
	'.html': 'text/html; charset=utf-8',
	'.js': 'application/javascript',
	'.css': 'text/css',
	'.json': 'application/json',
	'.webmanifest': 'application/manifest+json',
	'.svg': 'image/svg+xml',
	'.png': 'image/png',
	'.wasm': 'application/wasm'
};

let bumps = 0;

async function readFileOrNull(path) {
	try {
		return await readFile(path);
	} catch {
		return null;
	}
}

const server = createServer(async (req, res) => {
	const url = new URL(req.url ?? '/', 'http://localhost');
	if (!url.pathname.startsWith(`${BASE}/`)) {
		res.writeHead(404);
		res.end('not found');
		return;
	}
	const path = decodeURIComponent(url.pathname.slice(BASE.length));

	if (path === '/__bump') {
		bumps += 1;
		res.writeHead(200, { 'content-type': 'text/plain' });
		res.end(String(bumps));
		return;
	}
	if (path.startsWith('/api/')) {
		res.writeHead(503, { 'content-type': 'application/json', 'cache-control': 'no-store' });
		res.end('{"error":"offline test server"}');
		return;
	}

	const file = normalize(join(root, path));
	let body = file.startsWith(root) ? await readFileOrNull(file) : null;
	let type = TYPES[extname(file)] ?? 'application/octet-stream';
	if (body === null || path.endsWith('/')) {
		body = await readFileOrNull(join(root, 'index.html'));
		type = TYPES['.html'];
	}
	if (body === null) {
		res.writeHead(404);
		res.end('not found');
		return;
	}

	const headers = { 'content-type': type };
	if (path === '/service-worker.js') {
		body = Buffer.concat([body, Buffer.from(`\n// bump ${bumps}\n`)]);
		headers['cache-control'] = 'no-cache';
	} else if (path === '/manifest.webmanifest' || type === TYPES['.html']) {
		headers['cache-control'] = 'no-cache';
	} else if (path.startsWith('/_app/')) {
		headers['cache-control'] = 'public, max-age=2592000, immutable';
	}
	res.writeHead(200, headers);
	res.end(body);
});

server.listen(port, '127.0.0.1', () => console.log(`serving ${root} on http://127.0.0.1:${port}${BASE}/`));
