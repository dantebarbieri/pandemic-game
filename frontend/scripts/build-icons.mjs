// Regenerates the PWA icon set in static/icons/ from the original logo motif (static/logo.svg).
// Run from frontend/:  node scripts/build-icons.mjs
//
// The SVG is rasterized with the Chromium that Playwright already installs, so no native image
// library is needed. Variants:
//   icon-192 / icon-512      "any" purpose: the rounded logo tile, transparent corners
//   maskable-512             full-bleed tile, art kept inside the central 80 % safe zone
//   apple-touch-180          full-bleed tile (iOS rounds the corners itself)
//   favicon-32 / favicon-48  small raster fallbacks for the tab
// Also writes icons/contact-sheet.png only when --sheet <path> is given (used for evidence).

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from '@playwright/test';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const outDir = resolve(root, 'static/icons');
mkdirSync(outDir, { recursive: true });

const logo = readFileSync(resolve(root, 'static/logo.svg'), 'utf8');
const defs = /<defs>[\s\S]*?<\/defs>/.exec(logo)?.[0];
const art = logo.slice(logo.indexOf('/>', logo.indexOf('<rect')) + 2, logo.lastIndexOf('</svg>'));
if (!defs || !art.trim()) throw new Error('static/logo.svg no longer has the expected structure');

/** The logo art scaled around its center; `bleed` swaps the rounded tile for a full square. */
function svg({ bleed, scale }) {
	const tile = bleed
		? '<rect width="64" height="64" fill="url(#tile)"/>'
		: '<rect width="64" height="64" rx="14" fill="url(#tile)"/>';
	const body =
		scale === 1 ? art : `<g transform="translate(32 32) scale(${scale}) translate(-32 -32)">${art}</g>`;
	return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">${defs}${tile}${body}</svg>`;
}

const jobs = [
	{ file: 'icon-192.png', size: 192, svg: svg({ bleed: false, scale: 1 }) },
	{ file: 'icon-512.png', size: 512, svg: svg({ bleed: false, scale: 1 }) },
	{ file: 'maskable-512.png', size: 512, svg: svg({ bleed: true, scale: 0.92 }) },
	{ file: 'apple-touch-180.png', size: 180, svg: svg({ bleed: true, scale: 1.1 }) },
	{ file: 'favicon-32.png', size: 32, svg: svg({ bleed: false, scale: 1 }) },
	{ file: 'favicon-48.png', size: 48, svg: svg({ bleed: false, scale: 1 }) }
];

const browser = await chromium.launch();
try {
	const page = await browser.newPage();
	for (const job of jobs) {
		await page.setViewportSize({ width: job.size, height: job.size });
		await page.setContent(
			`<style>html,body{margin:0;background:transparent}svg{display:block;width:${job.size}px;height:${job.size}px}</style>${job.svg}`
		);
		await page.screenshot({
			path: resolve(outDir, job.file),
			omitBackground: true,
			clip: { x: 0, y: 0, width: job.size, height: job.size }
		});
		console.log('wrote', job.file);
	}

	const sheetAt = process.argv.indexOf('--sheet');
	if (sheetAt > 0) {
		const sheet = resolve(process.argv[sheetAt + 1]);
		mkdirSync(dirname(sheet), { recursive: true });
		const cell = (file, label, bg, mask) => {
			const b64 = readFileSync(resolve(outDir, file)).toString('base64');
			return `<figure style="background:${bg}"><div class="${mask ? 'mask' : ''}"><img src="data:image/png;base64,${b64}"></div><figcaption>${label}</figcaption></figure>`;
		};
		await page.setViewportSize({ width: 1100, height: 760 });
		await page.setContent(`<style>
			body{margin:0;padding:24px;font:14px system-ui;background:#444;color:#fff;display:flex;flex-wrap:wrap;gap:20px}
			figure{margin:0;padding:16px;border-radius:12px;text-align:center}
			img{width:200px;height:200px;display:block}
			.mask{width:200px;height:200px;overflow:hidden}
			.mask.circle{border-radius:50%}
			figcaption{margin-top:8px;color:#e0457b}
		</style>
		${cell('icon-512.png', 'icon-512 on dark', '#0f1823')}
		${cell('icon-512.png', 'icon-512 on light', '#ebe3cb')}
		${cell('icon-192.png', 'icon-192 on light', '#ffffff')}
		${cell('maskable-512.png', 'maskable-512 raw', '#ffffff')}
		${cell('maskable-512.png', 'maskable circle mask', '#ffffff', true).replace('class="mask"', 'class="mask circle"')}
		${cell('maskable-512.png', 'maskable squircle-ish', '#222').replace('class="mask"', 'class="mask" style="border-radius:28%"')}
		${cell('apple-touch-180.png', 'apple-touch-180', '#ffffff')}
		${cell('favicon-48.png', 'favicon-48', '#ffffff')}
		${cell('favicon-32.png', 'favicon-32', '#ffffff')}`);
		await page.screenshot({ path: sheet, fullPage: true });
		console.log('wrote', sheet);
	}
} finally {
	await browser.close();
}
