import type { Page } from '@playwright/test';
import { enterFakeRoom, installFakeRoom } from './fake-room';
import { expect, test } from './fixtures';
import { tabTo } from './helpers';

// The "Bot" badge and its bubble. Touch sizes and screen edges are in mobile.spec.ts.

const bubble = (page: Page) => page.getByTestId('bot-bubble');

async function setupWithTwoBots(page: Page) {
	await page.goto('./play?mode=local');
	await page.getByRole('radio', { name: '3', exact: true }).click();
	await page.getByLabel('Who plays seat 2').selectOption('heuristic');
	await page.getByLabel('Who plays seat 3').selectOption('planner');
	return {
		mia: page.getByRole('button', { name: 'Mia is a bot: Heuristic' }),
		leo: page.getByRole('button', { name: 'Leo is a bot: Planner' })
	};
}

test('the mouse opens the bubble on hover and a click keeps it open', async ({ page, isMobile }) => {
	test.skip(isMobile, 'needs a mouse');
	const { mia, leo } = await setupWithTwoBots(page);
	await mia.hover();
	await expect(bubble(page)).toContainText('Heuristic bot');
	await expect(bubble(page)).toContainText('Looks one action ahead');
	// The bubble itself can be hovered.
	await bubble(page).hover();
	await page.waitForTimeout(300);
	await expect(bubble(page)).toBeVisible();
	await page.mouse.move(2, 2);
	await expect(bubble(page)).toHaveCount(0);

	await mia.click();
	await page.mouse.move(2, 2);
	await page.waitForTimeout(300);
	await expect(bubble(page)).toBeVisible();
	await leo.hover();
	await expect(bubble(page)).toHaveCount(1);
	await expect(bubble(page)).toContainText('Planner bot');
	await leo.click();
	await leo.click();
	await page.waitForTimeout(300);
	await expect(bubble(page)).toHaveCount(0);
});

test('a tap opens the bubble; tapping again, elsewhere or scrolling closes it', async ({ page, isMobile }) => {
	test.skip(!isMobile, 'needs touch');
	const { mia, leo } = await setupWithTwoBots(page);
	await mia.tap();
	await page.waitForTimeout(400);
	await expect(bubble(page)).toBeVisible();
	await mia.tap();
	await expect(bubble(page)).toHaveCount(0);
	await mia.tap();
	await leo.tap();
	await expect(bubble(page)).toHaveCount(1);
	await expect(bubble(page)).toContainText('Planner bot');
	await page.getByRole('heading', { name: 'Pass-and-play' }).tap();
	await expect(bubble(page)).toHaveCount(0);
	await leo.tap();
	await expect(bubble(page)).toBeVisible();
	await page.evaluate(() => window.scrollBy(0, 60));
	await expect(bubble(page)).toHaveCount(0);
});

test('a mouse that rests on the badge does not undo a tap', async ({ page, isMobile }) => {
	test.skip(!isMobile, 'needs touch');
	const { mia } = await setupWithTwoBots(page);
	await mia.hover();
	await expect(bubble(page)).toBeVisible();
	await mia.tap();
	await expect(bubble(page)).toBeVisible();
	await mia.tap();
	await page.waitForTimeout(400);
	await expect(bubble(page)).toHaveCount(0);
});

test('the keyboard opens and closes the bubble, and it goes away with its seat', async ({ page }) => {
	const { mia } = await setupWithTwoBots(page);
	await page.getByLabel('Name for seat 1').focus();
	await tabTo(page, mia);
	await expect(bubble(page)).toHaveCount(0);
	await page.keyboard.press('Enter');
	await expect(mia).toHaveAttribute('aria-expanded', 'true');
	await expect(mia).toHaveAttribute('aria-controls', (await bubble(page).getAttribute('id'))!);
	await page.keyboard.press('Escape');
	await expect(bubble(page)).toHaveCount(0);
	await expect(mia).toBeFocused();
	await page.keyboard.press('Space');
	await expect(bubble(page)).toBeVisible();
	await page.getByLabel('Who plays seat 2').evaluate((el: HTMLSelectElement) => {
		el.value = '';
		el.dispatchEvent(new Event('change', { bubbles: true }));
	});
	await expect(mia).toHaveCount(0);
	await expect(bubble(page)).toHaveCount(0);
});

test('a stand-in keeps the name of the player who is away, until they are back', async ({ page }) => {
	const room = await installFakeRoom(page);
	room.standIn = true;
	await enterFakeRoom(page);
	const seats = page.getByRole('region', { name: 'Players' });
	const badge = seats.getByRole('button', { name: 'Friend is away, a bot is playing: Planner' });
	await badge.click();
	await expect(bubble(page)).toContainText('Planner bot');
	await expect(bubble(page)).toContainText('Playing for Friend while they are away.');
	await expect(seats.getByText('Friend', { exact: true })).toBeVisible();
	room.standIn = false;
	room.drop();
	await expect(badge).toHaveCount(0);
	await expect(bubble(page)).toHaveCount(0);
});
