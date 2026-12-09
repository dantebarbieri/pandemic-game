import { expect, test } from './fixtures';
import { finishTurn, startLocalGame, turnNumber } from './helpers';

/**
 * With seed 6 (three players) the first pawn starts in Atlanta and Washington, which is
 * one drive away, holds three cubes, so a drive followed by a treat is always possible.
 */
const SEED = 6;

test.describe('local game', () => {
	test('two players can start a game and end their actions', async ({ page }) => {
		await startLocalGame(page, { players: 2 });
		const actions = page.getByRole('region', { name: 'Actions' });
		await expect(actions.getByText(/4 actions left/)).toBeVisible();
		const turn = await turnNumber(page);
		await actions.getByRole('button', { name: 'End turn' }).click();
		await finishTurn(page, turn);
		// The next turn belongs to somebody else and starts with a full set of actions.
		await expect(page.getByRole('region', { name: 'Actions' }).getByText(/4 actions left/)).toBeVisible();
	});

	test('every hand stays public and turns change without a hand-over screen', async ({ page }) => {
		await page.goto('/');
		await page.getByRole('link', { name: /local pass-and-play/i }).click();
		await expect(page.getByRole('radiogroup', { name: /number of players/i })).toBeVisible();
		await expect(page.getByLabel(/^Hands/)).toHaveCount(0);

		await startLocalGame(page, { players: 3, difficulty: 'Heroic' });
		const teammates = page.getByRole('region', { name: 'Players' }).getByRole('listitem').filter({ hasNotText: 'You' });
		const expectTeammateHands = async () => {
			await expect(teammates).toHaveCount(2);
			for (const mate of await teammates.all()) {
				await expect(mate.locator('.cards > *').first()).toBeVisible();
				await expect(mate).not.toContainText(/hand hidden/i);
			}
		};
		await expectTeammateHands();
		const turn = await turnNumber(page);
		await page.getByRole('region', { name: 'Actions' }).getByRole('button', { name: 'End turn' }).click();
		await finishTurn(page, turn);
		await expect(page.getByRole('button', { name: /show my hand/i })).toHaveCount(0);
		await expectTeammateHands();
	});

	test('a pawn can drive to a neighbouring city and treat a disease there', async ({ page }) => {
		await startLocalGame(page, { players: 3, seed: SEED });
		const actions = page.getByRole('region', { name: 'Actions' });
		await expect(actions.getByText(/4 actions left/)).toBeVisible();

		await actions.getByRole('button', { name: 'Move…' }).click();
		const dialog = page.getByRole('dialog');
		await dialog.getByRole('searchbox', { name: /find a city/i }).fill('Washington');
		await dialog.getByRole('button', { name: /drive or ferry/i }).click();
		await expect(dialog).toBeHidden();
		await expect(actions.getByText(/3 actions left/)).toBeVisible();

		await actions.getByRole('button', { name: /^Treat .*\(3 cubes here\)/ }).click();
		await expect(actions.getByText(/2 actions left/)).toBeVisible();
		await expect(actions.getByRole('button', { name: /^Treat .*\(2 cubes here\)/ })).toBeVisible();
	});

	test('a highlighted city on the map can be clicked to travel there', async ({ page }) => {
		await startLocalGame(page, { players: 3, seed: SEED });
		const actions = page.getByRole('region', { name: 'Actions' });
		await page.getByRole('button', { name: /^Washington: move there/i }).click();
		const dialog = page.getByRole('dialog');
		if (await dialog.isVisible()) await dialog.getByRole('button', { name: /drive or ferry/i }).click();
		await expect(actions.getByText(/3 actions left/)).toBeVisible();
	});
});
