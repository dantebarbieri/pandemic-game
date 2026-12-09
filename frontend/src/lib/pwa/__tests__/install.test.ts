import { afterEach, describe, expect, it, vi } from 'vitest';

vi.hoisted(() => {
	(globalThis as Record<string, unknown>).$state = (v: unknown) => v;
});
import { INSTALL_DISMISSED_KEY, isStandalone, needsIosHint } from '../install.svelte';


const mq = (on: string[]) => (q: string) => ({ matches: on.some((m) => q.includes(m)) });

describe('isStandalone', () => {
	it('recognises app display modes and iOS standalone', () => {
		expect(isStandalone({ matchMedia: mq(['standalone']) })).toBe(true);
		expect(isStandalone({ matchMedia: mq(['minimal-ui']) })).toBe(true);
		expect(isStandalone({ matchMedia: mq([]), navigator: { standalone: true } })).toBe(true);
		expect(isStandalone({ matchMedia: mq([]), navigator: { standalone: false } })).toBe(false);
		expect(isStandalone({})).toBe(false);
	});
});

describe('needsIosHint', () => {
	const safari = 'Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 Version/17.0 Mobile/15E148 Safari/604.1';
	it('shows for iOS Safari only', () => {
		expect(needsIosHint({ userAgent: safari })).toBe(true);
		expect(needsIosHint({ userAgent: safari + ' CriOS/120' })).toBe(false);
		expect(needsIosHint({ userAgent: 'Mozilla/5.0 (Linux; Android 14) Chrome/120 Mobile Safari/537.36' })).toBe(false);
	});

	it('treats a touch-capable Mac (iPadOS) as iOS', () => {
		const ua = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Version/17.0 Safari/605.1.15';
		expect(needsIosHint({ userAgent: ua, platform: 'MacIntel', maxTouchPoints: 5 })).toBe(true);
		expect(needsIosHint({ userAgent: ua, platform: 'MacIntel', maxTouchPoints: 0 })).toBe(false);
	});
});

describe('InstallPrompt', () => {
	afterEach(() => vi.unstubAllGlobals());

	async function fresh() {
		vi.resetModules();
		vi.stubGlobal('$state', (value: unknown) => value);
		return (await import('../install.svelte')).InstallPrompt;
	}

	function win(stored: string | null) {
		const handlers = new Map<string, (e: Event) => void>();
		const store = new Map<string, string>(stored ? [[INSTALL_DISMISSED_KEY, stored]] : []);
		const localStorage = {
			getItem: (k: string) => store.get(k) ?? null,
			setItem: (k: string, v: string) => void store.set(k, v)
		};
		vi.stubGlobal('localStorage', localStorage);
		return {
			w: {
				matchMedia: mq([]),
				navigator: { userAgent: 'Chrome' },
				localStorage,
				addEventListener: (t: string, h: (e: Event) => void) => handlers.set(t, h)
			} as unknown as Window,
			handlers,
			store
		};
	}

	it('becomes visible on beforeinstallprompt and can be installed once', async () => {
		const InstallPrompt = await fresh();
		const { w, handlers } = win(null);
		const p = new InstallPrompt();
		p.start(w);
		expect(p.visible).toBe(false);
		const prompt = vi.fn(() => Promise.resolve());
		const ev = Object.assign(new Event('beforeinstallprompt'), {
			prompt,
			userChoice: Promise.resolve({ outcome: 'accepted' as const })
		});
		handlers.get('beforeinstallprompt')?.(ev);
		expect(p.visible).toBe(true);
		expect(await p.install()).toBe('accepted');
		expect(prompt).toHaveBeenCalledOnce();
		expect(await p.install()).toBe('unavailable');
		expect(p.visible).toBe(false);
	});

	it('remembers a dismissal and stays hidden', async () => {
		const InstallPrompt = await fresh();
		const first = win(null);
		const p = new InstallPrompt();
		p.start(first.w);
		first.handlers.get('beforeinstallprompt')?.(
			Object.assign(new Event('beforeinstallprompt'), { prompt: vi.fn(), userChoice: Promise.resolve({ outcome: 'dismissed' as const }) })
		);
		p.dismiss();
		expect(first.store.get(INSTALL_DISMISSED_KEY)).toBe('1');
		expect(p.visible).toBe(false);

		const again = new InstallPrompt();
		again.start(win('1').w);
		expect(again.dismissed).toBe(true);
	});
});
