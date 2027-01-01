import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';
import type { ReplayBundle } from '../src/lib/replay/bundle.ts';

test('local finished game reviews both human and bot seats offline', async ({ page }) => {
	const b: ReplayBundle = JSON.parse(readFileSync('fixtures/replays/2/heuristic-2p-introductory.json', 'utf8'));
	const save = {
		history: JSON.stringify({ rules: b.rules_rev, config: b.header.config,
			actions: b.steps.slice(1).map(s => ({ actor: s.actor_seat, action: s.action })) }),
		names: ['Alex', 'Bot'], bots: [null, 'heuristic'], reported: true
	};
	await page.addInitScript(data => sessionStorage.setItem('pandemic:local-game', data), JSON.stringify(save));
	await page.route('**/api/replays/**', route => route.abort());
	await page.goto('./play?mode=local');
	await page.getByRole('button', { name: 'Review decisions' }).click();
	const panel = page.getByRole('region', { name: 'Postgame review' });
	await expect(panel.getByText(/City card luck/)).toBeVisible();
	await expect(panel.getByRole('combobox')).toHaveValue('0');
	await panel.getByRole('combobox').selectOption({ index: 1 });
	await expect(panel.getByText(/Played line/).first()).toBeVisible();
});

test('review a finished replay and return to the position before a choice', async ({ page }) => {
	await page.goto('./replay');
	await page.getByTestId('replay-file').setInputFiles('fixtures/replays/2/heuristic-2p-introductory.json');
	await page.getByRole('button', { name: 'Review decisions' }).click();
	const panel = page.getByRole('region', { name: 'Postgame review' });
	await expect(panel.getByText(/City card luck/)).toBeVisible();
	await panel.getByRole('combobox').selectOption({ index: 1 });
	const jump = panel.getByRole('button', { name: /Before step/ }).nth(1);
	const step = Number((await jump.textContent())?.split(' ').at(-1));
	await jump.click();
	await expect(page.getByTestId('replay-step')).toContainText(`Step ${step - 1} of`);
	expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
});
