// Install affordances: Chromium's `beforeinstallprompt` and the manual iOS Share-sheet hint.

export const INSTALL_DISMISSED_KEY = 'pandemic:install-dismissed';

export interface InstallEvent extends Event {
	prompt(): Promise<void>;
	userChoice: Promise<{ outcome: 'accepted' | 'dismissed' }>;
}

/** Already running as an installed app (any of the app-like display modes, or iOS standalone). */
export function isStandalone(env: {
	matchMedia?: (q: string) => { matches: boolean };
	navigator?: object;
}): boolean {
	if ((env.navigator as { standalone?: boolean } | undefined)?.standalone === true) return true;
	const mq = env.matchMedia;
	if (!mq) return false;
	return ['standalone', 'minimal-ui', 'fullscreen'].some((m) => mq(`(display-mode: ${m})`).matches);
}

/** iPhone, iPad and iPadOS (which reports as a touch-capable Mac) in Safari: no install event exists. */
export function needsIosHint(nav: {
	userAgent: string;
	platform?: string;
	maxTouchPoints?: number;
}): boolean {
	const ua = nav.userAgent;
	const ios =
		/iPad|iPhone|iPod/.test(ua) || (nav.platform === 'MacIntel' && (nav.maxTouchPoints ?? 0) > 1);
	// Other iOS browsers cannot add to the Home Screen the same way; only Safari gets the hint.
	return ios && /Safari/.test(ua) && !/CriOS|FxiOS|EdgiOS|OPiOS/.test(ua);
}

export class InstallPrompt {
	/** The browser handed over an install prompt that can be shown on demand. */
	available = $state(false);
	ios = $state(false);
	standalone = $state(false);
	dismissed = $state(false);
	#event: InstallEvent | null = null;
	#started = false;

	/** The card is worth showing: not installed, not waved away, and installable somehow. */
	get visible(): boolean {
		return !this.standalone && !this.dismissed && (this.available || this.ios);
	}

	start(win: Window = window) {
		if (this.#started) return;
		this.#started = true;
		this.standalone = isStandalone(win);
		this.ios = needsIosHint(win.navigator);
		try {
			this.dismissed = win.localStorage.getItem(INSTALL_DISMISSED_KEY) === '1';
		} catch {
			this.dismissed = false;
		}
		win.addEventListener('beforeinstallprompt', (e) => {
			e.preventDefault();
			this.#event = e as InstallEvent;
			this.available = true;
		});
		win.addEventListener('appinstalled', () => {
			this.#event = null;
			this.available = false;
			this.standalone = true;
		});
	}

	async install(): Promise<'accepted' | 'dismissed' | 'unavailable'> {
		const event = this.#event;
		if (!event) return 'unavailable';
		this.#event = null;
		this.available = false;
		await event.prompt();
		const { outcome } = await event.userChoice;
		return outcome;
	}

	dismiss() {
		this.dismissed = true;
		try {
			localStorage.setItem(INSTALL_DISMISSED_KEY, '1');
		} catch {
			// Storage is blocked: the card just comes back next visit.
		}
	}
}

export const installPrompt = new InstallPrompt();
