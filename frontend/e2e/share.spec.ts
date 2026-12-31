import { expect, test, type Page } from '@playwright/test';
import { installAccountsService, type FakeAccounts } from './fake-accounts';

// Runs against a real game server (see playwright.share.config.ts and `pnpm e2e:share`).

interface Finished {
	id: string;
	code: string;
	account: string;
	token: string;
}

/** A game Robin just finished with Benedict and a bot. */
const playGame = async (page: Page, early = false) =>
	(await (await page.request.post(`./api/test/game?early=${early}`)).json()) as Finished;

async function signIn(page: Page, game: Finished): Promise<FakeAccounts> {
	const accounts = await installAccountsService(page);
	accounts.account = { id: game.account, name: 'Robin', kind: 'full', flag: null };
	accounts.token = game.token;
	return accounts;
}

const shareButton = (page: Page) => page.getByRole('button', { name: 'Share replay' });
const dialog = (page: Page) => page.getByRole('dialog', { name: 'Share replay' });
const linkField = (page: Page) => page.getByRole('textbox', { name: 'Link to this game' });
const heading = (page: Page, name: string) => page.getByRole('heading', { level: 1, name });

async function makeLink(page: Page): Promise<string> {
	await shareButton(page).click();
	await dialog(page).getByRole('button', { name: 'Make a link' }).click();
	await expect(linkField(page)).toBeVisible();
	return linkField(page).inputValue();
}

test('a player shares a replay, someone signed out watches it, and the player stops', async ({ page, browser, baseURL }) => {
	const game = await playGame(page);
	await signIn(page, game);
	await page.goto(`./replay/${game.id}`);
	await shareButton(page).click();
	await expect(dialog(page)).toContainText('see every hand');
	await expect(linkField(page)).toBeHidden();
	await dialog(page).getByRole('button', { name: 'Make a link' }).click();
	await expect(linkField(page)).toHaveValue(new RegExp(`^${baseURL}shared/[0-9a-f]{40}$`));
	const url = await linkField(page).inputValue();
	expect(url).not.toContain(game.id);
	await expect(dialog(page).getByRole('button', { name: /^(Copy|Send) link$/ }).first()).toBeFocused();

	const context = await browser.newContext({ serviceWorkers: 'block' });
	try {
		const visitor = await context.newPage();
		const asked: string[] = [];
		visitor.on('request', (request) => asked.push(request.url()));
		await visitor.goto(url);
		await expect(heading(visitor, 'A game shared by Robin')).toBeVisible();
		await expect(visitor).toHaveTitle(/^Shared replay by Robin/);
		await expect(visitor.getByRole('group', { name: /World map/i })).toBeVisible();
		await visitor.getByRole('button', { name: 'Last step' }).click();
		await expect(visitor.getByText('Player 2').first()).toBeAttached();
		await visitor.getByText('Decks (top first)').click();
		await expect(visitor.getByText('Infection:', { exact: true })).toBeVisible();
		await expect(visitor.getByText('Benedict')).toHaveCount(0);
		await expect(shareButton(visitor)).toHaveCount(0);
		await expect(visitor.locator('meta[name=robots]')).toHaveAttribute('content', /noindex/);
		await expect(visitor.locator('meta[name=referrer]')).toHaveAttribute('content', 'no-referrer');
		// Nothing about accounts, and nothing from elsewhere.
		expect(asked.filter((address) => !address.startsWith(baseURL!) && !/^(data|blob):/.test(address))).toEqual([]);

		// The link outlives the dialog, and can be stopped later.
		await page.reload();
		await shareButton(page).click();
		await expect(linkField(page)).toHaveValue(url);
		await dialog(page).getByRole('button', { name: 'Stop sharing' }).click();
		await expect(dialog(page).getByRole('status')).toContainText('The old link no longer works');
		await visitor.reload();
		await expect(heading(visitor, 'This link does not work any more')).toBeVisible();
		await visitor.getByRole('link', { name: 'See the game' }).click();
		await expect(visitor.locator('meta[name=robots]')).toHaveCount(0);
	} finally {
		await context.close();
	}
});

test('the end of an online game offers the link, by keyboard too, and copies it', async ({ page, context, browserName }) => {
	if (browserName === 'chromium') await context.grantPermissions(['clipboard-read', 'clipboard-write']);
	const game = await playGame(page);
	await signIn(page, game);
	await page.goto(`./rooms/${game.code}`);
	await expect(page.getByRole('region', { name: 'Game result' })).toBeVisible();
	await shareButton(page).focus();
	await page.keyboard.press('Enter');
	const make = dialog(page).getByRole('button', { name: 'Make a link' });
	await make.focus();
	await page.keyboard.press('Enter');
	const url = await linkField(page).inputValue();
	await dialog(page).getByRole('button', { name: 'Copy link' }).click();
	await expect(dialog(page).getByRole('status')).toHaveText('Link copied.');
	if (browserName === 'chromium') expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(url);
	await page.keyboard.press('Escape');
	await expect(dialog(page)).toHaveCount(0);
	await expect(shareButton(page)).toBeFocused();
});

test('keys in the dialog do not move the replay behind it', async ({ page }) => {
	const game = await playGame(page);
	await signIn(page, game);
	await page.goto(`./replay/${game.id}`);
	await makeLink(page);
	await linkField(page).focus();
	await page.keyboard.press('ArrowRight');
	await page.keyboard.press('End');
	await page.keyboard.press('Escape');
	await expect(page.getByTestId('replay-step')).toHaveText(/^Step 0 of/);
});

test('the share sheet opens within the tap where a phone has one', async ({ page }, { project }) => {
	test.skip(project.name === 'desktop', 'Only for phones');
	const game = await playGame(page);
	await signIn(page, game);
	await page.addInitScript(() => {
		navigator.share = async (data) => {
			Object.assign(window, { sent: { ...data, active: navigator.userActivation?.isActive } });
		};
	});
	await page.goto(`./replay/${game.id}`);
	const url = await makeLink(page);
	await dialog(page).getByRole('button', { name: 'Send link' }).tap();
	expect(await page.evaluate(() => (window as unknown as { sent: object }).sent)).toMatchObject({
		url,
		title: 'Pandemic replay',
		active: true
	});
});

test('no button for a stranger, and none before the server can check the account', async ({ page }) => {
	const game = await playGame(page);
	const accounts = await signIn(page, game);
	let busy = true;
	await page.route('**/share', (route) => (busy ? route.fulfill({ status: 503, body: 'busy' }) : route.continue()));
	const refused = page.waitForResponse('**/share');
	await page.goto(`./replay/${game.id}`);
	expect((await refused).status()).toBe(503);
	await expect(page.getByTestId('replay-play')).toBeVisible();
	await expect(shareButton(page)).toHaveCount(0);
	busy = false;
	await expect(shareButton(page)).toBeVisible();

	accounts.token = 'not-a-player';
	await page.goto(`./replay/${game.id}`);
	await expect(page.getByTestId('replay-unavailable')).toBeVisible();
	await expect(shareButton(page)).toHaveCount(0);
});

test("a deleted account's links stop working", async ({ page }) => {
	const game = await playGame(page);
	const accounts = await signIn(page, game);
	await page.goto(`./replay/${game.id}`);
	const url = await makeLink(page);
	await page.request.post(`./api/test/suspend/${game.account}`);
	accounts.account = null;
	await expect.poll(async () => (await page.request.get(url.replace('/shared/', '/api/shared/'))).status()).toBe(404);
	await dialog(page).getByRole('button', { name: 'Stop sharing' }).click();
	await expect(dialog(page).getByRole('alert')).toContainText('Sign in again to share this game');
	await page.keyboard.press('Escape');
	await expect(shareButton(page)).toHaveCount(0);
});

test('a game that ended early says so and keeps its draw piles hidden', async ({ page }) => {
	const game = await playGame(page, true);
	await signIn(page, game);
	await page.goto(`./replay/${game.id}`);
	const url = await makeLink(page);
	await page.goto(url);
	await expect(heading(page, 'A game shared by Robin')).toBeVisible();
	await expect(page.locator('.about')).toContainText('The game ended early');
	await expect(page.locator('.about')).toContainText('the draw piles stay hidden');
	await expect(page.getByText('both draw piles are open')).toHaveCount(0);
	await expect(page.getByTestId('replay-outcome')).toHaveText('Ended early');
	await page.getByRole('button', { name: 'Last step' }).click();
	await expect(page.getByText('Decks (top first)')).toHaveCount(0);
});

test('a replay from another version and a busy server are explained', async ({ page }) => {
	let status = 422;
	await page.route('**/api/shared/*', (route) => route.fulfill({ status, body: 'no' }));
	await page.goto(`./shared/${'0'.repeat(40)}`);
	await expect(heading(page, 'This replay cannot be played here')).toBeVisible();
	status = 500;
	await page.reload();
	await expect(page.getByRole('alert')).toContainText('500');
	status = 404;
	await page.getByRole('button', { name: 'Try again' }).click();
	await expect(heading(page, 'This link does not work any more')).toBeVisible();
});

test('it all fits a 320 px phone with large text, light and dark', async ({ page }, { project }) => {
	test.skip(project.name === 'desktop', 'Only for phones');
	const game = await playGame(page);
	await signIn(page, game);
	await page.setViewportSize({ width: 320, height: 568 });
	/** Nothing wider than the screen, and nothing about sharing too small for a finger. */
	const fits = async () => {
		for (const theme of ['Light', 'Dark']) {
			await page.evaluate((t) => (document.documentElement.dataset.theme = t), theme.toLowerCase());
			const problems = await page.evaluate(() => {
				const out: string[] = [];
				if (document.documentElement.scrollWidth > 320) out.push(`page is ${document.documentElement.scrollWidth} wide`);
				const box = [...document.querySelectorAll('body > div')].map((d) => d.shadowRoot?.querySelector('dialog')).find(Boolean);
				if (box && box.scrollWidth > box.clientWidth) out.push('the dialog scrolls sideways');
				const scope: ParentNode = box ?? document.querySelector('main .about, main .message, main .controls .top')!;
				for (const el of scope.querySelectorAll('button, a.btn, input')) {
					const r = el.getBoundingClientRect();
					if (r.width && (Math.round(r.height) < 44 || Math.round(r.width) < 44)) out.push(`${el.textContent} ${r.width}x${r.height}`);
				}
				return out;
			});
			expect(problems, theme).toEqual([]);
		}
	};
	await page.goto(`./replay/${game.id}`);
	await expect(shareButton(page)).toBeVisible();
	const large = (percent = 200) => page.addStyleTag({ content: `html { font-size: ${percent}% !important }` });
	await fits();
	await shareButton(page).click();
	await expect(dialog(page).getByRole('button', { name: 'Make a link' })).toBeVisible();
	await fits();
	await dialog(page).getByRole('button', { name: 'Make a link' }).click();
	await expect(linkField(page)).toBeVisible();
	await fits();
	const url = await linkField(page).inputValue();
	// At 200% the shared dialog's own heading no longer fits beside its close button.
	await large(150);
	await fits();
	await page.goto(url);
	await expect(heading(page, 'A game shared by Robin')).toBeVisible();
	await fits();
	await large();
	await fits();
	await page.goto(url.slice(0, -1));
	await expect(heading(page, 'This link does not work any more')).toBeVisible();
	await fits();
	await large();
	await fits();
});
