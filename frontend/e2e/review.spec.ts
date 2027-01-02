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
	const category = panel.getByRole('button', { name: /^(?!All )\w+ ([2-9]|\d{2,})$/ }).first();
	const count = Number((await category.getAttribute('aria-label'))!.split(' ').at(-1));
	await category.click();
	const links = panel.getByRole('button', { name: /Before step/ });
	await expect(links).toHaveCount(count);
	const positions = (await links.allTextContents()).map(s => Number(s.split(' ').at(-1)) - 1);
	await links.nth(1).click();
	const step = page.getByTestId('replay-step');
	await expect(step).toContainText(`Step ${positions[1]} of`);
	await panel.getByRole('button', { name: 'Previous insight' }).click();
	await expect(step).toContainText(`Step ${positions[0]} of`);
	await panel.getByRole('button', { name: 'Next insight' }).click();
	await expect(step).toContainText(`Step ${positions[1]} of`);
	expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
});
