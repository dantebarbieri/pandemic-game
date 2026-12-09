import { expect, test } from './fixtures';
import { finishTurn, revealIfHandoff, startLocalGame, turnNumber } from './helpers';

/**
 * With seed 6 (three players, open hands) the first pawn starts in Atlanta and Washington, which is
 * one drive away, holds three cubes, so a drive followed by a treat is always possible.
 */
const SEED = 6;

test.describe('local game', () => {
	test('two players can start a game and end their actions', async ({ page }) => {
		await startLocalGame(page, { players: 2 });
		await revealIfHandoff(page);
		const actions = page.getByRole('region', { name: 'Actions' });
		await expect(actions.getByText(/4 actions left/)).toBeVisible();
		const turn = await turnNumber(page);
		await actions.getByRole('button', { name: /end actions early/i }).click();
		await finishTurn(page, turn);
		await revealIfHandoff(page);
		// The next turn belongs to somebody else and starts with a full set of actions.
		await expect(page.getByRole('region', { name: 'Actions' }).getByText(/4 actions left/)).toBeVisible();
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
