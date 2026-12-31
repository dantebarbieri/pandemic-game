import { defineConfig } from '@playwright/test';
import { MOBILE } from './e2e/devices';

// The PWA flow needs a production build (`pnpm build`), served by scripts/serve-build.mjs on its
// own port so it never touches the default dev-server suite. Run it with `pnpm e2e:pwa`.
const PORT = 5184;

export default defineConfig({
	testDir: './e2e',
	testMatch: /pwa\.spec\.ts/,
	timeout: 60_000,
	workers: 1,
	reporter: [['list']],
	use: { ...MOBILE, baseURL: `http://127.0.0.1:${PORT}/pandemic/`, serviceWorkers: 'allow', trace: 'retain-on-failure' },
	projects: [{ name: 'pwa' }],
	webServer: {
		command: `node scripts/serve-build.mjs`,
		env: { PORT: String(PORT) },
		url: `http://127.0.0.1:${PORT}/pandemic/manifest.webmanifest`,
		reuseExistingServer: false,
		timeout: 30_000
	}
});
