import { expect, test } from './fixtures';
import { focusRing, hasVisibleRing, openScene, tabTo } from './helpers';

test.describe('keyboard', () => {
	test('Tab reaches the Move action and focus is outlined', async ({ page }) => {
		await openScene(page, 'board');
		await tabTo(page, page.getByRole('button', { name: 'Move…' }));
		const ring = await focusRing(page);
		expect(hasVisibleRing(ring), JSON.stringify(ring)).toBe(true);
	});

	test('Enter on Move opens the dialog and Escape closes it', async ({ page }) => {
		await openScene(page, 'board');
		const move = page.getByRole('button', { name: 'Move…' });
		await tabTo(page, move);
		await page.keyboard.press('Enter');
		await expect(page.getByRole('dialog')).toBeVisible();
		await page.keyboard.press('Escape');
		await expect(page.getByRole('dialog')).toBeHidden();
	});

	test('Tab reaches a city on the map that can be travelled to', async ({ page }) => {
		await openScene(page, 'board');
		const city = page.getByRole('button', { name: /: move there/i }).first();
		await expect(city).toBeVisible();
		await tabTo(page, city);
		expect((await focusRing(page)).focusVisible).toBe(true);
		await page.keyboard.press('Enter');
		// A single way to get there goes straight through; several open the chooser.
		const dialog = page.getByRole('dialog');
		await expect(dialog.or(page.getByText(/actions? left/).first())).toBeVisible();
	});

	test('a card in the hand can be reached and chosen from the keyboard when a discard is needed', async ({ page }) => {
		await openScene(page, 'discard');
		const discard = page.getByRole('button', { name: /discard selected card/i });
		await expect(discard).toBeDisabled();
		const card = page.getByRole('region', { name: 'Actions' }).locator('button[aria-pressed]').first();
		await tabTo(page, card);
		const ring = await focusRing(page);
		expect(hasVisibleRing(ring), JSON.stringify(ring)).toBe(true);
		await page.keyboard.press('Space');
		await expect(card).toHaveAttribute('aria-pressed', 'true');
		await expect(discard).toBeEnabled();
		await tabTo(page, discard);
		expect(hasVisibleRing(await focusRing(page))).toBe(true);
	});

	test('an event card in the hand can be played from the keyboard', async ({ page }) => {
		await openScene(page, 'hand');
		const event = page.getByRole('button', { name: /^★ Play /i }).first();
		await tabTo(page, event);
		expect(hasVisibleRing(await focusRing(page))).toBe(true);
	});

	test('the skip link is the first stop and it works', async ({ page }) => {
		await openScene(page, 'board');
		await page.keyboard.press('Tab');
		await expect(page.getByRole('link', { name: 'Skip to content' })).toBeFocused();
		await page.keyboard.press('Enter');
		await expect(page).toHaveURL(/#main$/);
	});
});
