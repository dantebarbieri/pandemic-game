import { expect, test } from './fixtures';

test.describe('smoke', () => {
	test('the landing page loads', async ({ page }) => {
		await page.goto('./');
		await expect(page.getByRole('heading', { level: 1, name: 'Pandemic' })).toBeVisible();
		await expect(page.getByRole('link', { name: /local pass-and-play/i })).toBeVisible();
		await expect(page.getByRole('link', { name: /play online/i })).toBeVisible();
	});

	test('the rules page loads', async ({ page }) => {
		await page.goto('./rules');
		await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
	});

	test('the online entry screen loads', async ({ page }) => {
		await page.goto('./play');
		await expect(page.getByRole('button', { name: /create/i }).first()).toBeVisible();
	});

	test('the lab is hidden from crawlers and from the navigation', async ({ page }) => {
		await page.goto('./lab');
		await expect(page.locator('meta[name="robots"]')).toHaveAttribute('content', /noindex/);
		await expect(page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: /lab/i })).toHaveCount(0);
		await page.goto('./');
		await expect(page.getByRole('link', { name: /lab/i })).toHaveCount(0);
	});
});
