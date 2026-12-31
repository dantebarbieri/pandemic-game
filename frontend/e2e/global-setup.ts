import { chromium, type FullConfig } from '@playwright/test';

// Vite's dev server optimizes dependencies lazily and reloads the page when it finds new ones.
// Visiting every route once up front keeps that out of the specs.
const WARM_UP = ['./', './rules', './play?mode=local', './lab', './lab?scene=board', './lab?scene=lobby', './lab?scene=local-setup'];

export default async function globalSetup(config: FullConfig) {
	const baseURL = config.projects[0].use.baseURL ?? 'http://127.0.0.1:5183';
	const browser = await chromium.launch();
	try {
		const page = await browser.newPage();
		for (const path of WARM_UP) {
			await page.goto(new URL(path, baseURL).toString(), { waitUntil: 'networkidle' });
		}
		await page.waitForTimeout(500);
		await page.close();
	} finally {
		await browser.close();
	}
}
