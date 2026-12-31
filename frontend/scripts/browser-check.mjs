// Drives the production build in a real browser with the real server, behind a proxy that serves it
// at /pandemic/ with the prefix removed, as games.danteb.com does. Beside it are a stand-in portal at
// / and another game at /skyjo/, to show that this game leaves them alone, and an accounts service
// where nobody is signed in. Needs `pnpm build`, a server
// (`cargo build -p pandemic-server`) and a browser (`pnpm exec playwright install chromium webkit`).
//
//   pnpm check:browser [--browser webkit] [--server path/to/pandemic-server]
//                      [--frontend http://127.0.0.1:8080]
//
// `--frontend` tests a running frontend container's nginx instead of serving build/ from here. Its
// /api/ is not used: that always goes to the server started here.
import { spawn } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { existsSync, mkdtempSync, readFileSync, rmSync, statSync } from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import { tmpdir } from 'node:os';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import * as playwright from '@playwright/test';

const root = fileURLToPath(new URL('../../', import.meta.url));
const build = join(root, 'frontend/build');
const BASE = '/pandemic';
const { values: options } = parseArgs({
	options: {
		browser: { type: 'string', default: 'chromium' },
		server: { type: 'string', default: join(root, 'target/debug/pandemic-server') },
		frontend: { type: 'string' }
	}
});
for (const [path, fix] of [
	[join(build, 'index.html'), 'pnpm build'],
	[options.server, 'cargo build -p pandemic-server']
]) {
	if (!existsSync(path)) {
		console.error(`${path} is missing; run: ${fix}`);
		process.exit(1);
	}
}

const TYPES = {
	'.css': 'text/css',
	'.html': 'text/html',
	'.js': 'text/javascript',
	'.json': 'application/json',
	'.png': 'image/png',
	'.svg': 'image/svg+xml',
	'.wasm': 'application/wasm',
	'.webmanifest': 'application/manifest+json'
};

const freePort = () =>
	new Promise((resolve) => {
		const probe = net.createServer().listen(0, '127.0.0.1', () => {
			const { port } = probe.address();
			probe.close(() => resolve(port));
		});
	});

/** What docker/nginx.conf does for files: the file, 404 for a missing build asset, else the app shell. */
function serveFile(path, response) {
	const file = join(build, normalize(decodeURIComponent(path)));
	const found = file.startsWith(build) && existsSync(file) && statSync(file).isFile();
	if (!found && path.startsWith('/_app/')) return response.writeHead(404).end();
	const served = found ? file : join(build, 'index.html');
	response.writeHead(200, { 'content-type': TYPES[extname(served)] ?? 'application/octet-stream' });
	response.end(readFileSync(served));
}

/** The shared host. */
async function startHost(api) {
	const host = { down: false, requests: [] };
	const page = (title) => `<!doctype html><title>${title}</title><h1>${title}</h1>`;
	const forward = (target, path, request, response) => {
		const { hostname, port } = new URL(target);
		const upstream = http.request({ hostname, port, path, method: request.method, headers: request.headers }, (answer) => {
			response.writeHead(answer.statusCode, answer.headers);
			answer.pipe(response);
		});
		upstream.on('error', () => response.writeHead(502).end());
		request.pipe(upstream);
	};
	const server = http.createServer(async (request, response) => {
		const { pathname, search } = new URL(request.url, 'http://host.invalid');
		host.requests.push(pathname);
		const html = (body) => response.writeHead(200, { 'content-type': 'text/html' }).end(body);
		if (pathname === '/') return html(page('Portal'));
		if (pathname === '/skyjo/') return html(page('Skyjo'));
		const json = (body) => response.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(body));
		if (pathname === '/accounts/v1/session/ensure') return json({ account: null });
		if (pathname === BASE) return response.writeHead(302, { location: `${BASE}/` }).end();
		if (!pathname.startsWith(`${BASE}/`)) return response.writeHead(404).end();
		if (host.down) return request.socket.destroy();
		const path = pathname.slice(BASE.length);
		// The server here runs without accounts, which needs a real accounts service.
		if (path === '/api/meta') {
			const meta = await (await fetch(api + path)).json();
			return json({ ...meta, accounts: { public_url: 'https://issuer.invalid', rated_rooms: false } });
		}
		if (path.startsWith('/api/')) return forward(api, path + search, request, response);
		if (options.frontend) return forward(options.frontend, path + search, request, response);
		serveFile(path, response);
	});
	server.on('upgrade', (request, socket, head) => {
		host.requests.push(request.url.split('?')[0]);
		if (host.down || !request.url.startsWith(`${BASE}/api/`)) return socket.destroy();
		const { hostname, port } = new URL(api);
		const upstream = net.connect(port, hostname, () => {
			const headers = request.rawHeaders.map((part, i) => (i % 2 ? `${part}\r\n` : `${part}: `)).join('');
			upstream.write(`GET ${request.url.slice(BASE.length)} HTTP/1.1\r\n${headers}\r\n`);
			upstream.write(head);
			socket.pipe(upstream).pipe(socket);
		});
		upstream.on('error', () => socket.destroy());
		socket.on('error', () => upstream.destroy());
	});
	await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
	host.origin = `http://localhost:${server.address().port}`;
	host.site = host.origin + BASE;
	host.close = () => {
		server.close();
		server.closeAllConnections();
	};
	return host;
}

let failed = 0;
function check(ok, what, detail = '') {
	if (!ok) failed += 1;
	console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}${!ok && detail ? `: ${detail}` : ''}`);
}

const button = (page, name) => page.getByRole('button', { name, exact: true });
const board = (page) => page.getByRole('group', { name: /World map/i });
const nameBox = (page) => page.getByLabel('Your name');
const pathsOf = (page) => page.$$eval('a[href]', (links) => links.filter((link) => link.origin === location.origin).map((link) => link.pathname));
const inside = (path) => path === '/' || path.startsWith(`${BASE}/`);
/** Links may also lead to the accounts pages. */
const staysHere = async (page) => (await pathsOf(page)).every((path) => inside(path) || path.startsWith('/accounts/'));

const turnOf = async (page) => Number(/\d+/.exec(await page.getByText(/^Turn \d+$/).first().textContent())[0]);

/** Presses whatever moves the game on until turn `target`, so any bot in between has played. */
async function playTo(page, target) {
	const next = page.getByRole('button', { name: /^(End turn|End anyway|Pass|Discard selected card.*)$/ });
	// Over the hand limit, a card has to be picked first.
	const card = page.getByRole('region', { name: 'Actions' }).locator('button[aria-pressed="false"]').first();
	for (let i = 0; i < 240; i++) {
		if ((await turnOf(page)) >= target) return true;
		if (await page.getByText('Choose one to discard').isVisible()) await card.click({ timeout: 500 }).catch(() => {});
		for (const one of (await next.all()).reverse()) await one.click({ timeout: 500 }).catch(() => {});
		await page.waitForTimeout(250);
	}
	return false;
}

async function startWithBot(page) {
	await page.getByLabel('Who plays seat 2').selectOption('heuristic');
	await page.getByRole('button', { name: /deal the cards/i }).click();
	await board(page).waitFor();
}

/** Plays a room out over the socket: two people who only end their turns. Resolves to its code. */
async function playOut(site, watch) {
	const post = async (path, body) => (await fetch(`${site}/api${path}`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })).json();
	const made = await post('/rooms', { player_name: 'Eve' });
	const code = made.room_code;
	const joined = await post(`/rooms/${code}/join`, { player_name: 'Fay' });
	const sockets = [made, joined].map((seat) => new WebSocket(`${site.replace('http', 'ws')}/api/rooms/${code}/ws?token=${seat.session_token}`));
	await Promise.all(sockets.map((socket) => new Promise((resolve) => (socket.onopen = resolve))));
	const over = new Promise((resolve) => {
		sockets.forEach((socket) => {
			socket.onmessage = ({ data }) => {
				const { state, rev } = JSON.parse(data);
				if (!state?.legal) return;
				if (state.outcome) return resolve();
				const pick = ['EndActions', 'PassWindow', 'Discard'].map((type) => state.legal.find((action) => action.type === type)).find(Boolean);
				if (pick) socket.send(JSON.stringify({ type: 'Action', rev, action: pick }));
			};
		});
	});
	await watch(code);
	sockets[0].send(JSON.stringify({ type: 'StartGame' }));
	await over;
	return () => sockets.forEach((socket) => socket.close());
}

async function checkSite(browser, host) {
	const { origin, site } = host;
	const errors = [];
	const open = async (context) => {
		const page = await context.newPage();
		page.on('pageerror', (error) => errors.push(String(error)));
		// WebKit words a request cut off by leaving the page this way.
		const leaving = /^Fetch API cannot load http.* due to access control checks\.$/;
		page.on('console', (message) => message.type() === 'error' && !leaving.test(message.text()) && errors.push(message.text()));
		return page;
	};
	const visitor = () => browser.newContext({ reducedMotion: 'reduce' });
	const ann = await open(await visitor());

	// What other games, and an older build of this one, left in the browser.
	await ann.goto(`${origin}/`);
	await ann.evaluate(async () => {
		await (await caches.open('skyjo-1')).put('/skyjo/x', new Response('kept'));
		await caches.open('pandemic-shell-old');
		localStorage.setItem('skyjo:name', 'kept');
	});

	await ann.goto(site);
	const portal = ann.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'All games' });
	await portal.waitFor();
	check(ann.url() === `${site}/`, 'home opens', ann.url());
	check((await portal.getAttribute('href')) === '/', '"All games" leads to the portal');
	check(await staysHere(ann), 'home links stay inside the game');

	await ann.getByRole('link', { name: 'Sign in' }).waitFor();
	check(true, 'a signed-out visitor is offered a sign-in');

	await ann.evaluate(() => navigator.serviceWorker.ready);
	await ann.waitForFunction(async () => navigator.serviceWorker.controller && !(await caches.keys()).includes('pandemic-shell-old'));
	const worker = await ann.evaluate(async () => ({
		scopes: (await navigator.serviceWorker.getRegistrations()).map((registration) => registration.scope),
		caches: await caches.keys()
	}));
	check(worker.scopes.join() === `${site}/`, 'the worker is scoped to the game', worker.scopes.join());
	check(worker.caches.includes('skyjo-1'), "the worker keeps another game's cache", worker.caches.join());

	await ann.getByRole('link', { name: 'Local pass-and-play' }).click();
	await ann.waitForURL(`${site}/play?mode=local`);
	await startWithBot(ann);
	const local = await turnOf(ann);
	check(await playTo(ann, local + 2), 'local game: the bot takes its turn');
	await ann.reload();
	await board(ann).waitFor();
	check((await turnOf(ann)) >= local + 2, 'local game: a refresh keeps it');
	await button(ann, 'Replay').click();
	await ann.waitForURL(`${site}/replay?from=local`);
	await ann.getByTestId('replay-outcome').waitFor();
	check(true, 'replay of the local game');

	const bo = await open(await visitor());
	await bo.goto(`${site}/play`);
	await nameBox(bo).fill('Bo');
	await button(bo, 'Create a room').click();
	const invite = await bo.getByLabel('Join link').inputValue();
	const code = invite.slice(-4);
	check(invite === `${site}/play/${code}` && bo.url() === invite, 'invite link', `${invite} at ${bo.url()}`);
	const cy = await open(await visitor());
	await cy.goto(invite);
	await nameBox(cy).fill('Cy');
	await button(cy, 'Join as a player').click();
	await cy.getByLabel('Join link').waitFor();
	await button(bo, 'Start game').click();
	for (const page of [bo, cy]) await board(page).waitFor();
	const mover = (await button(bo, 'End turn').isVisible()) ? bo : cy;
	const other = mover === bo ? cy : bo;
	const online = await turnOf(other);
	await button(mover, 'End turn').click();
	await button(mover, 'End anyway').click();
	for (let i = 0; i < 60 && (await turnOf(other)) === online; i++) {
		for (const page of [mover, other]) {
			if (await button(page, 'Pass').isVisible()) await button(page, 'Pass').click();
		}
		await other.waitForTimeout(250);
	}
	check((await turnOf(other)) === online + 1, 'online game: a turn reaches the other player over the WebSocket');
	await other.reload();
	await button(other, 'End turn').waitFor();
	check((await turnOf(other)) === online + 1, 'online game: a refresh keeps the seat');

	const di = await open(await visitor());
	await di.goto(`${site}/rooms/${code}`);
	const back = new URL(await di.locator('main').getByRole('link', { name: 'Sign in' }).getAttribute('href'));
	check(back.searchParams.get('return_to') === `${BASE}/rooms/${code}`, '/rooms/{code} offers a sign-in that comes back');
	await di.getByRole('link', { name: 'Open without signing in' }).click();
	await di.waitForURL(`${site}/play/${code}`);
	check((await di.getByLabel('Room code').inputValue()) === code, '/rooms/{code} leads to the room');

	const done = await playOut(site, async (finished) => {
		await di.goto(`${site}/play/${finished}`);
		await nameBox(di).fill('Di');
		await button(di, 'Watch as a spectator').click();
		await di.getByLabel('Join link').waitFor();
	});
	await di.getByRole('link', { name: 'Watch the replay' }).click();
	await di.getByTestId('replay-outcome').waitFor();
	done();
	const ref = new URL(di.url()).searchParams.get('ref');
	check(di.url() === `${site}/replay?ref=${ref}`, 'finished game: "Watch the replay" opens it', di.url());
	const ed = await open(await visitor());
	await ed.goto(`${site}/replay/${ref}`);
	await ed.getByTestId('replay-outcome').waitFor();
	check(true, 'replay link in a fresh browser');

	const party = `${site}/party/${randomUUID()}`;
	await ed.goto(`${party}#name=Ed`);
	await ed.waitForURL(/\/pandemic\/play\/[A-Z0-9]{4}$/);
	const fay = await open(await visitor());
	await fay.goto(`${party}#name=Fay`);
	await fay.waitForURL(ed.url());
	await ed.getByRole('region', { name: 'Players' }).getByText('Fay').waitFor();
	check(true, 'party link seats both players in one room');

	for (const path of ['/rules', '/play', '/replay', '/simulate', '/lab']) {
		await fay.goto(site + path);
		await fay.locator('main').locator('h1, h2').first().waitFor();
		check(await staysHere(fay), `${path} opens directly`);
	}

	const keys = await ann.evaluate(() => [...Object.keys(localStorage), ...Object.keys(sessionStorage)]);
	check(keys.includes('skyjo:name'), "another game's storage is kept");
	// SvelteKit keeps scroll positions under its own names, per page load.
	const foreign = keys.filter((key) => key !== 'skyjo:name' && !/^(pandemic:|sveltekit:)/.test(key));
	check(foreign.length === 0, 'storage names start with the game', foreign.join());

	for (const path of ['/', '/skyjo/']) {
		await ann.goto(origin + path);
		check(await ann.evaluate(() => navigator.serviceWorker.controller === null), `the worker does not control ${path}`);
	}

	check(errors.length === 0, 'no page errors', errors.join(' | '));
	await ann.goto(`${site}/`);
	await ann.waitForFunction(() => navigator.serviceWorker.controller);
	host.down = true;
	await ann.reload();
	await ann.getByRole('link', { name: 'Local pass-and-play' }).waitFor();
	check(true, 'offline: home reloads');
	await ann.goto(party);
	await ann.getByRole('heading', { name: 'Join the game' }).waitFor();
	check(true, 'offline: a deep link gets the app');
	await ann.goto(`${site}/play?mode=local`);
	await board(ann).waitFor();
	const offline = await turnOf(ann);
	check(await playTo(ann, offline + 2), 'offline: the local game goes on, and the bot plays');
	await button(ann, 'Quit').click();
	await button(ann, 'Quit game').click();
	await startWithBot(ann);
	check(await playTo(ann, (await turnOf(ann)) + 2), 'offline: a new local game starts, and the bot plays');
	host.down = false;

	const stray = host.requests.filter((path) => !inside(path) && !['/skyjo/', BASE, '/favicon.ico', '/accounts/v1/session/ensure'].includes(path));
	check(stray.length === 0, 'nothing was requested outside the game but whether someone is signed in', [...new Set(stray)].join());
}

const state = mkdtempSync(join(tmpdir(), 'pandemic-check-'));
const port = await freePort();
const env = { PATH: process.env.PATH, PANDEMIC_PORT: String(port), PANDEMIC_ADMIN_ADDR: 'none', PANDEMIC_CORS_ORIGIN: '', STATE_DIR: state, RUST_LOG: 'warn' };
const game = spawn(options.server, { env, stdio: 'inherit' });
const api = `http://127.0.0.1:${port}`;
let browser, host;
try {
	for (let i = 0; i < 100 && !(await fetch(`${api}/api/health`).catch(() => null))?.ok; i++) {
		await new Promise((resolve) => setTimeout(resolve, 100));
	}
	browser = await playwright[options.browser].launch();
	host = await startHost(api);
	await checkSite(browser, host);
} catch (error) {
	check(false, 'the check ran to the end', String(error));
} finally {
	await browser?.close();
	host?.close();
	game.kill();
	rmSync(state, { recursive: true, force: true });
}
console.log(failed ? `${failed} failed` : 'browser check: ok');
process.exit(failed ? 1 : 0);
