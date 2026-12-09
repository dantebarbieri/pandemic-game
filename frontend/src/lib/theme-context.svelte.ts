import { getContext, setContext } from 'svelte';

const THEME_KEY = Symbol('pandemic:theme');
const STORAGE_KEY = 'pandemic:theme';

export type ThemeMode = 'auto' | 'light' | 'dark';
export type ResolvedTheme = 'light' | 'dark';

export interface ThemeStore {
	/** What the UI should render right now. */
	get resolved(): ResolvedTheme;
	/** The user's choice: `auto` follows `prefers-color-scheme`. */
	get mode(): ThemeMode;
	setMode(mode: ThemeMode): void;
}

function isMode(value: unknown): value is ThemeMode {
	return value === 'auto' || value === 'light' || value === 'dark';
}

function loadStoredMode(): ThemeMode {
	if (typeof localStorage === 'undefined') return 'auto';
	const raw = localStorage.getItem(STORAGE_KEY);
	return isMode(raw) ? raw : 'auto';
}

export function resolveTheme(mode: ThemeMode, systemDark: boolean): ResolvedTheme {
	if (mode === 'light') return 'light';
	if (mode === 'dark') return 'dark';
	return systemDark ? 'dark' : 'light';
}

export function createThemeStore(): ThemeStore {
	let mode = $state<ThemeMode>('auto');
	let systemDark = $state(true);

	if (typeof window !== 'undefined') {
		mode = loadStoredMode();
		if (window.matchMedia) {
			const mql = window.matchMedia('(prefers-color-scheme: dark)');
			systemDark = mql.matches;
			mql.addEventListener('change', (e) => {
				systemDark = e.matches;
			});
		}
	}

	const resolved = $derived(resolveTheme(mode, systemDark));

	return {
		get resolved() {
			return resolved;
		},
		get mode() {
			return mode;
		},
		setMode(next: ThemeMode) {
			mode = next;
			if (typeof localStorage === 'undefined') return;
			if (next === 'auto') localStorage.removeItem(STORAGE_KEY);
			else localStorage.setItem(STORAGE_KEY, next);
		}
	};
}

export function provideTheme(store: ThemeStore): ThemeStore {
	setContext(THEME_KEY, store);
	return store;
}

export function useTheme(): ThemeStore {
	const store = getContext<ThemeStore | undefined>(THEME_KEY);
	if (!store) throw new Error('useTheme() called outside the layout');
	return store;
}
