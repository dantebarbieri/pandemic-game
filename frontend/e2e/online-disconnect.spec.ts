import { expect, test } from './fixtures';
import { enterFakeRoom, installFakeRoom } from './fake-room';

// Online rooms must say so when they are not live, never present the last state as current, and
// never queue actions for later. The room server is faked; see fake-room.ts.

test.describe('online room connection', () => {
	test('a dropped socket shows the banner, pauses the board and recovers on retry', async ({ page }) => {
		const room = await installFakeRoom(page);
		await enterFakeRoom(page);

		const actions = page.getByRole('region', { name: 'Actions' });
		await expect(page.getByTestId('disconnected-banner')).toHaveCount(0);
		await expect(page.locator('.game')).not.toHaveAttribute('data-stale', 'true');
		await expect(actions.getByRole('button', { disabled: false }).first()).toBeVisible();

		room.up = false;
		room.drop();
		const banner = page.getByTestId('disconnected-banner');
		await expect(banner).toBeVisible();
		await expect(banner).toHaveAttribute('role', 'alert');
		await expect(page.getByTestId('stale-label')).toBeVisible();
		await expect(page.locator('.game')).toHaveAttribute('data-stale', 'true');
		await expect(actions.getByRole('button', { disabled: false })).toHaveCount(0);

		// Nothing was sent while the room was unreachable.
		expect(room.received.filter((m) => m.type === 'Action')).toEqual([]);

		room.up = true;
		await banner.getByRole('button', { name: /retry now/i }).click();
		await expect(banner).toHaveCount(0);
		await expect(page.getByTestId('stale-label')).toHaveCount(0);
		await expect(actions.getByRole('button', { disabled: false }).first()).toBeVisible();
		expect(room.connections).toBeGreaterThanOrEqual(2);
	});

	test('the browser going offline pauses the board even while the socket looks open', async ({ page, context }) => {
		await installFakeRoom(page);
		await enterFakeRoom(page);
		const actions = page.getByRole('region', { name: 'Actions' });

		await context.setOffline(true);
		await expect(page.getByTestId('disconnected-banner')).toBeVisible();
		await expect(page.getByTestId('offline-banner')).toBeVisible();
		await expect(actions.getByRole('button', { disabled: false })).toHaveCount(0);

		await context.setOffline(false);
		await expect(page.getByTestId('disconnected-banner')).toHaveCount(0);
		await expect(page.getByTestId('offline-banner')).toHaveCount(0);
		await expect(actions.getByRole('button', { disabled: false }).first()).toBeVisible();
	});

	test('the room entry screen explains being offline and keeps the local game available', async ({ page, context }) => {
		await page.goto('./play');
		await page.getByLabel('Your name').fill('Tester');
		await context.setOffline(true);
		await expect(page.getByTestId('entry-offline')).toBeVisible();
		await expect(page.getByRole('button', { name: /create a room/i })).toBeDisabled();
		await expect(page.getByTestId('entry-offline')).toContainText(/local game works offline/i);
		await context.setOffline(false);
		await expect(page.getByRole('button', { name: /create a room/i })).toBeEnabled();
	});
});
