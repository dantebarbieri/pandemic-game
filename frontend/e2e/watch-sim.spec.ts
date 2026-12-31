import { expect, test } from './fixtures';

test.describe('watching simulated games', () => {
	test('a simulated game opens in the replay viewer with the bots\' reasoning', async ({ page }) => {
		await page.goto('./simulate');
		await page.getByLabel('Games').fill('1');
		await page.getByTestId('sim-run').click();
		await expect(page.getByTestId('sim-stats')).toBeVisible({ timeout: 30_000 });
		await page.locator('summary', { hasText: 'Games' }).click();
		const seed = await page.locator('tbody code').first().textContent();
		await page.getByTestId('sim-watch').first().click();
		await expect(page).toHaveURL(/\/replay\?seed=/);
		await expect(page.getByTestId('replay-sim-seed')).toContainText(seed ?? 'missing');
		await expect(page.getByRole('region', { name: 'Replay controls' })).toBeVisible();
		await page.getByTestId('replay-next').click();
		await expect(page.getByText(/Why the bot chose this/).first()).toBeVisible();
	});

	test('a game can be watched by entering its seed', async ({ page }) => {
		await page.goto('./simulate');
		await expect(page.getByTestId('sim-watch-go')).toBeDisabled();
		await page.getByTestId('sim-watch-seed').fill('42');
		await page.getByTestId('sim-watch-go').click();
		await expect(page).toHaveURL(/seed=42&difficulty=Introductory&lineup=heuristic%2Cheuristic/);
		await expect(page.getByTestId('replay-outcome')).toBeVisible();
	});

	test('a bad watch link explains itself', async ({ page }) => {
		await page.goto('./replay?seed=1&lineup=heuristic,genius');
		await expect(page.getByRole('alert')).toContainText('genius');
	});
});
