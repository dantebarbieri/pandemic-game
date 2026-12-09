import { expect, test } from './fixtures';
import { enterFakeRoom, installFakeRoom } from './fake-room';
import { openScene, revealIfHandoff, startLocalGame, turnNumber } from './helpers';

// Turn planning: steps stay undoable until End turn unless a Forecast locks them. Undo and Reset follow the authoritative state.

const SEED = 6;

test.describe('planning in a local game', () => {
	test('four actions leave the turn open; Undo, Reset and End turn work', async ({ page }) => {
		await startLocalGame(page, { players: 3, seed: SEED });
		const actions = page.getByRole('region', { name: 'Actions' });
		const turn = await turnNumber(page);
		const undo = actions.getByRole('button', { name: /^Undo/ });
		const reset = actions.getByRole('button', { name: /^Reset to/ });

		// Nothing to undo yet, and the reason is on screen.
		await expect(undo).toHaveAttribute('aria-disabled', 'true');
		await expect(actions.getByTestId('plan-reasons')).toContainText('Nothing to undo yet');
		await expect(actions.getByTestId('plan-caption')).toContainText('can be undone until End turn');

		await actions.getByRole('button', { name: 'Move…' }).click();
		const dialog = page.getByRole('dialog');
		await dialog.getByRole('searchbox', { name: /find a city/i }).fill('Washington');
		await dialog.getByRole('button', { name: /drive or ferry/i }).click();
		await expect(dialog).toBeHidden();
		for (let left = 2; left >= 0; left--) {
			await actions.getByRole('button', { name: /^Treat .*cubes? here/ }).click();
			await expect(actions.getByText(new RegExp(`${left} actions? left`))).toBeVisible();
		}

		// No draw happened: still the same turn, End turn waits for the player.
		await expect(actions.getByRole('button', { name: 'End turn' })).toBeVisible();
		expect(await turnNumber(page)).toBe(turn);
		await expect(undo).not.toHaveAttribute('aria-disabled', 'true');
		await expect(undo).toContainText(/treated/i);

		await undo.click();
		await expect(actions.getByText(/1 action left/)).toBeVisible();

		// Reset asks first; keeping the plan changes nothing.
		await reset.click();
		await expect(actions.getByText('Reset turn?')).toBeVisible();
		await actions.getByRole('button', { name: 'Keep plan' }).click();
		await expect(actions.getByText('Reset turn?')).toBeHidden();
		await expect(actions.getByText(/1 action left/)).toBeVisible();

		await reset.click();
		await actions.getByRole('button', { name: 'Confirm' }).click();
		await expect(actions.getByText(/4 actions left/)).toBeVisible();
		await expect(undo).toHaveAttribute('aria-disabled', 'true');
		await expect(reset).toHaveAttribute('aria-disabled', 'true');
	});

	test('Ctrl+Z undoes the newest step', async ({ page }) => {
		await startLocalGame(page, { players: 3, seed: SEED });
		const actions = page.getByRole('region', { name: 'Actions' });
		await page.getByRole('button', { name: /^Washington: move there/i }).click();
		const dialog = page.getByRole('dialog');
		if (await dialog.isVisible()) await dialog.getByRole('button', { name: /drive or ferry/i }).click();
		await expect(actions.getByText(/3 actions left/)).toBeVisible();
		await page.keyboard.press('Control+z');
		await expect(actions.getByText(/4 actions left/)).toBeVisible();
	});

	test('End turn locks Undo and Reset at once, even while the draw is still playing', async ({ page }) => {
		await startLocalGame(page, { players: 3, seed: SEED });
		const actions = page.getByRole('region', { name: 'Actions' });
		await actions.getByRole('button', { name: 'Move…' }).click();
		await page.getByRole('dialog').getByRole('searchbox', { name: /find a city/i }).fill('Washington');
		await page.getByRole('dialog').getByRole('button', { name: /drive or ferry/i }).click();
		await expect(actions.getByText(/3 actions left/)).toBeVisible();
		await actions.getByRole('button', { name: 'End turn' }).click();
		const undo = actions.getByRole('button', { name: /^Undo/ });
		await expect(undo).toHaveAttribute('aria-disabled', 'true');
		await page.keyboard.press('Control+z');
		await expect(actions.getByRole('button', { name: /^Reset to/ })).toHaveAttribute('aria-disabled', 'true');
		await revealIfHandoff(page);
		await expect(page.getByText(/Turn \d+/).first()).toBeVisible();
	});
});

test.describe('planning scenes', () => {
	test('undo history: Undo names the step, Reset needs a confirmation', async ({ page }) => {
		await openScene(page, 'planning');
		const actions = page.getByRole('region', { name: 'Actions' });
		await expect(actions.getByText(/2 actions left/)).toBeVisible();
		await expect(actions.getByRole('button', { name: /^Undo: .*(drove|moved)/i })).toBeVisible();
		await actions.getByRole('button', { name: /^Undo/ }).click();
		await expect(actions.getByText(/3 actions left/)).toBeVisible();
		await actions.getByRole('button', { name: /^Reset to start of turn/ }).click();
		await actions.getByRole('button', { name: 'Confirm' }).click();
		await expect(actions.getByText(/4 actions left/)).toBeVisible();
	});

	test('with reduced motion Undo and Reset still restore the state at once', async ({ page }) => {
		await page.emulateMedia({ reducedMotion: 'reduce' });
		await openScene(page, 'planning');
		const actions = page.getByRole('region', { name: 'Actions' });
		await actions.getByRole('button', { name: /^Undo/ }).click();
		await expect(actions.getByText(/3 actions left/)).toBeVisible();
		await expect(page.locator('.rewind')).toHaveCount(0);
	});

	test('a Forecast locks earlier steps and Reset goes back to just after it', async ({ page }) => {
		await openScene(page, 'forecast-barrier');
		const actions = page.getByRole('region', { name: 'Actions' });
		await expect(actions.getByRole('button', { name: 'Reset to after Forecast' })).toBeVisible();
		await expect(actions.getByTestId('plan-barrier')).toContainText(/locked/i);
		// The general hint must not promise more than the barrier note allows.
		await expect(actions.getByTestId('plan-caption')).toContainText('unless a Forecast locks them');
		await actions.getByRole('button', { name: /^Undo/ }).click();
		// Only the drive could be taken back; what is left is locked.
		await expect(actions.getByRole('button', { name: /^Undo/ })).toHaveAttribute('aria-disabled', 'true');
		await expect(actions.getByTestId('plan-reasons')).toContainText(/Forecast/);
	});

	test('a pending victory is claimed, not automatic; Undo takes the cure back', async ({ page }) => {
		await openScene(page, 'victory-pending');
		const actions = page.getByRole('region', { name: 'Actions' });
		await expect(actions.getByTestId('plan-caption')).toContainText(/all four cures/i);
		await expect(page.getByRole('region', { name: 'Game result' })).toHaveCount(0);
		await actions.getByRole('button', { name: /^Undo/ }).click();
		await expect(actions.getByRole('button', { name: 'Claim victory' })).toHaveCount(0);
		await expect(actions.getByRole('button', { name: 'End turn' })).toBeVisible();
	});

	test('Claim victory ends the game', async ({ page }) => {
		await openScene(page, 'victory-pending');
		await page.getByRole('region', { name: 'Actions' }).getByRole('button', { name: 'Claim victory' }).click();
		await expect(page.getByRole('region', { name: 'Game result' })).toBeVisible();
	});
});

test.describe('planning online', () => {
	test('a saved game from older turn rules is cleared with a notice', async ({ page }) => {
		await page.addInitScript(() => {
			sessionStorage.setItem(
				'pandemic:local-game',
				JSON.stringify({ history: '{"rules":0}', names: ['A', 'B'], difficulty: 'Introductory', openHands: true })
			);
		});
		await page.goto('/play?mode=local');
		await expect(page.getByTestId('old-save-notice')).toBeVisible();
		expect(await page.evaluate(() => sessionStorage.getItem('pandemic:local-game'))).toBeNull();
	});

	test('actions carry the room revision; a stale one is refused with a toast and a resync', async ({ page }) => {
		const room = await installFakeRoom(page);
		await enterFakeRoom(page);
		const actions = page.getByRole('region', { name: 'Actions' });
		await page.getByRole('button', { name: /^.+: move there/i }).first().click();
		const dialog = page.getByRole('dialog');
		if (await dialog.isVisible()) await dialog.getByRole('button', { name: /drive or ferry/i }).click();
		await expect(actions.getByText(/3 actions left/)).toBeVisible();
		const first = room.received.find((m) => m.type === 'Action');
		expect(first?.rev).toBe(1);

		room.bumpSilently();
		await actions.getByRole('button', { name: /^Undo/ }).click();
		await expect(page.getByText(/The board changed/)).toBeVisible();
		// Refused: the board is still where it was, and it is usable again.
		await expect(actions.getByText(/3 actions left/)).toBeVisible();
		await actions.getByRole('button', { name: /^Undo/ }).click();
		await expect(actions.getByText(/4 actions left/)).toBeVisible();
	});

	test('a teammate who just played an event can take it back', async ({ page }) => {
		const room = await installFakeRoom(page, 4);
		await enterFakeRoom(page);
		room.teammate({ type: 'PlayEvent', play: { type: 'OneQuietNight' }, source: 'Hand' });
		const actions = page.getByRole('region', { name: 'Actions' });
		await expect(page.getByText(/one quiet night/i).first()).toBeVisible();
		await expect(actions.getByRole('button', { name: /^Undo: .*quiet night/i })).toBeVisible();
	});
});
