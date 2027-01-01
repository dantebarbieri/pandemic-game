import { expect, test, type Locator, type Page } from '@playwright/test';
import { endTurn, finishTurn, startLocalGame, turnNumber } from './helpers';

// Runs against a production build (see playwright.pwa.config.ts and `pnpm e2e:pwa`).

async function controlled(page: Page): Promise<void> {
	await expect
		.poll(() => page.evaluate(() => !!navigator.serviceWorker.controller), { timeout: 30_000 })
		.toBe(true);
}

/** Opens the app once online and waits until the worker has precached the shell and controls the page. */
async function installed(page: Page, path = './'): Promise<void> {
	await page.goto(path);
	await page.evaluate(() => navigator.serviceWorker.ready);
	await page.reload();
	await controlled(page);
}

test('the manifest is complete and every icon is a real image of its declared size', async ({ page, request }) => {
	const res = await request.get('./manifest.webmanifest');
	expect(res.status()).toBe(200);
	expect(res.headers()['content-type']).toContain('manifest+json');
	expect(res.headers()['cache-control']).toContain('no-cache');
	const m = await res.json();
	for (const key of ['name', 'short_name', 'start_url', 'scope', 'id', 'theme_color', 'background_color']) {
		expect(m[key], key).toBeTruthy();
	}
	expect(m.display).toBe('standalone');
	await page.goto('./');
	await expect(page.locator('link[rel="manifest"]')).toHaveAttribute('href', /manifest\.webmanifest/);

	const purposes = new Set<string>();
	for (const icon of m.icons as { src: string; sizes: string; type: string; purpose?: string }[]) {
		purposes.add(icon.purpose ?? 'any');
		const r = await request.get(icon.src);
		expect(r.status(), icon.src).toBe(200);
		expect(r.headers()['content-type']).toContain(icon.type);
		if (icon.type !== 'image/png') continue;
		const [w, h] = icon.sizes.split('x').map(Number);
		const body = await r.body();
		expect(body.readUInt32BE(16), `${icon.src} width`).toBe(w);
		expect(body.readUInt32BE(20), `${icon.src} height`).toBe(h);
	}
	expect(purposes.has('maskable')).toBe(true);
	expect((m.icons as { sizes: string }[]).some((i) => i.sizes === '192x192')).toBe(true);
	expect((m.icons as { sizes: string }[]).some((i) => i.sizes === '512x512')).toBe(true);
});

test('the worker registers, takes control and precaches the shell including the wasm', async ({ page }) => {
	await installed(page);
	const cached = await page.evaluate(async () => {
		const out: string[] = [];
		for (const name of await caches.keys()) {
			for (const req of await (await caches.open(name)).keys()) out.push(new URL(req.url).pathname);
		}
		return out;
	});
	expect(cached.some((p) => p.endsWith('.wasm'))).toBe(true);
	expect(cached).toContain('/pandemic/manifest.webmanifest');
	expect(cached.some((p) => p.startsWith('/pandemic/icons/'))).toBe(true);
	expect(cached.some((p) => p.includes('/api'))).toBe(false);
	expect(cached.every((p) => p.startsWith('/pandemic/') && !p.includes('/pandemic/pandemic'))).toBe(true);
});

test('the shell loads offline on every route and says it is offline', async ({ page, context }) => {
	await installed(page);
	await context.setOffline(true);
	for (const [path, heading] of [
		['./', /./],
		['./play', /./],
		['./rules', /./]
	] as const) {
		await page.goto(path);
		await expect(page.locator('main')).toBeVisible();
		await expect(page.locator('main')).toContainText(heading);
		await expect(page.getByTestId('offline-banner')).toBeVisible();
	}
	await page.goto('./play/ABCD');
	await expect(page.locator('main')).toBeVisible();
});

test('a local game is played offline and survives an offline reload', async ({ page, context }) => {
	await startLocalGame(page, { seed: 31 });
	await page.evaluate(() => navigator.serviceWorker.ready);
	await page.reload();
	await controlled(page);
	await context.setOffline(true);
	await expect(page.getByTestId('offline-banner')).toBeVisible();

	const turn = await turnNumber(page);
	await endTurn(page);
	await finishTurn(page, turn);
	const after = await turnNumber(page);

	await page.reload();
	await expect(page.getByRole('group', { name: /World map/i })).toBeVisible();
	expect(await turnNumber(page)).toBe(after);
	await expect(page.getByTestId('offline-banner')).toBeVisible();
});

test('/api is never answered from a cache', async ({ page, context }) => {
	await installed(page);
	const online = await page.evaluate(async () => (await fetch('/pandemic/api/rooms/ABCD')).status);
	expect(online).toBe(503);
	await context.setOffline(true);
	const offline = await page.evaluate(async () => {
		try {
			return (await fetch('/pandemic/api/rooms/ABCD')).status;
		} catch {
			return 'network-error';
		}
	});
	expect(offline).toBe('network-error');
});

test('a new version waits behind an "Update available" prompt until the player reloads', async ({ page, request }) => {
	await installed(page);
	await expect(page.getByTestId('update-prompt')).toHaveCount(0);
	const firstController = await page.evaluate(() => navigator.serviceWorker.controller?.scriptURL);

	await request.get('./__bump');
	await page.evaluate(async () => {
		const reg = await navigator.serviceWorker.getRegistration();
		await reg?.update();
	});
	const prompt = page.getByTestId('update-prompt');
	await expect(prompt).toBeVisible({ timeout: 20_000 });
	await expect(prompt).toContainText('Update available');
	// Nothing took over by itself: the page is still on the old worker until Reload is pressed.
	expect(await page.evaluate(() => navigator.serviceWorker.controller?.scriptURL)).toBe(firstController);

	await Promise.all([page.waitForEvent('load'), prompt.getByRole('button', { name: 'Reload' }).click()]);
	await expect(page.getByTestId('update-prompt')).toHaveCount(0);
	await controlled(page);
});

/** True when the center and four inset points of `button` all land on the button itself. */
async function unobstructed(button: Locator): Promise<boolean> {
	return button.evaluate((el) => {
		const r = el.getBoundingClientRect();
		if (r.top < 0 || r.left < 0 || r.bottom > innerHeight || r.right > innerWidth) return false;
		const points = [
			[0.5, 0.5],
			[0.15, 0.2],
			[0.85, 0.2],
			[0.15, 0.8],
			[0.85, 0.8]
		];
		return points.every(([x, y]) => {
			const hit = document.elementFromPoint(r.left + r.width * x, r.top + r.height * y);
			return !!hit && (hit === el || el.contains(hit));
		});
	});
}

function overlaps(a: { x: number; y: number; width: number; height: number }, b: typeof a): boolean {
	return a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
}

for (const size of [
	{ width: 360, height: 740 },
	{ width: 412, height: 915 },
	{ width: 844, height: 390 }
]) {
	test(`at ${size.width}x${size.height} Reload and Later stay clear of a toast shown at the same time`, async ({
		page,
		request
	}) => {
		await page.setViewportSize(size);
		await startLocalGame(page, { seed: 31 });
		await page.evaluate(() => navigator.serviceWorker.ready);
		await page.reload();
		await controlled(page);

		await request.get('./__bump');
		await page.evaluate(async () => {
			await (await navigator.serviceWorker.getRegistration())?.update();
		});
		await expect(page.getByTestId('update-prompt')).toBeVisible({ timeout: 20_000 });

		// Reopening with a game in progress and a new version waiting raises both notices at once.
		await page.reload();
		const toast = page.getByTestId('toast').filter({ hasText: 'Continuing the game' });
		const prompt = page.getByTestId('update-prompt');
		await expect(toast).toBeVisible();
		await expect(prompt).toBeVisible();

		const toastBoxes = await Promise.all((await page.getByTestId('toast').all()).map((t) => t.boundingBox()));
		for (const name of ['Reload', 'Later']) {
			const button = prompt.getByRole('button', { name });
			const box = await button.boundingBox();
			expect(box, name).not.toBeNull();
			for (const t of toastBoxes) expect(overlaps(box!, t!), `${name} under a toast`).toBe(false);
			expect(await unobstructed(button), `${name} tappable`).toBe(true);
		}
		await expect(toast).toBeVisible();

		// A short timeout: if a toast covered Later, the tap would only land after the toast expired.
		await prompt.getByRole('button', { name: 'Later' }).tap({ timeout: 1500 });
		await expect(prompt).toHaveCount(0);
		await expect(toast).toBeVisible();
	});
}

test('a shared replay comes only from the network', async ({ page, context }) => {
	await installed(page);
	const link = `./shared/${'0'.repeat(40)}`;
	await page.goto(link);
	await expect(page.getByRole('heading', { name: 'Shared replay' })).toBeVisible();
	const kept = await page.evaluate(async () => {
		const out: string[] = [];
		for (const name of await caches.keys()) for (const r of await (await caches.open(name)).keys()) out.push(r.url);
		return out;
	});
	expect(kept.length).toBeGreaterThan(0);
	expect(kept.filter((url) => url.includes('/shared/'))).toEqual([]);
	await context.setOffline(true);
	await expect(page.goto(link)).rejects.toThrow();
});
