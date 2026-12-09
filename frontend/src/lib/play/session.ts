import type { Difficulty } from './types';

export type SessionRole = 'player' | 'spectator';

export interface OnlineSession {
	code: string;
	token: string;
	role: SessionRole;
	/** Lobby slot for players, spectator index for spectators. */
	index: number;
	name: string;
}

export interface LocalSave {
	history: string;
	names: string[];
	difficulty: Difficulty;
	openHands: boolean | null;
}

export interface LocalSetup {
	players: number;
	difficulty: Difficulty;
	openHands: boolean | null;
	names: string[];
}

export const DEFAULT_LOCAL_SETUP: LocalSetup = {
	players: 2,
	difficulty: 'Standard',
	openHands: null,
	names: []
};

const SESSION_KEY = 'pandemic:online-session';
const LOCAL_KEY = 'pandemic:local-game';
const SETUP_KEY = 'pandemic:local-setup';
const NAME_KEY = 'pandemic:player-name';

export const MAX_NAME_LENGTH = 24;

type StorageLike = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;

function sessionStore(): StorageLike | null {
	return typeof sessionStorage === 'undefined' ? null : sessionStorage;
}

function localStore(): StorageLike | null {
	return typeof localStorage === 'undefined' ? null : localStorage;
}

function readJson(raw: string | null): unknown {
	if (!raw) return null;
	try {
		return JSON.parse(raw);
	} catch {
		return null;
	}
}

export function parseSession(raw: string | null): OnlineSession | null {
	const v = readJson(raw);
	if (!v || typeof v !== 'object') return null;
	const s = v as Partial<OnlineSession>;
	if (
		typeof s.code !== 'string' ||
		typeof s.token !== 'string' ||
		typeof s.index !== 'number' ||
		(s.role !== 'player' && s.role !== 'spectator')
	) {
		return null;
	}
	return {
		code: s.code,
		token: s.token,
		role: s.role,
		index: s.index,
		name: typeof s.name === 'string' ? s.name : ''
	};
}

/** The stored session, only if it belongs to `code` (when given). */
export function loadSession(code?: string, store: StorageLike | null = sessionStore()): OnlineSession | null {
	if (!store) return null;
	const s = parseSession(store.getItem(SESSION_KEY));
	if (!s) return null;
	if (code !== undefined && s.code !== code) return null;
	return s;
}

export function saveSession(session: OnlineSession, store: StorageLike | null = sessionStore()) {
	store?.setItem(SESSION_KEY, JSON.stringify(session));
}

export function clearSession(store: StorageLike | null = sessionStore()) {
	store?.removeItem(SESSION_KEY);
}

export function loadPlayerName(store: StorageLike | null = localStore()): string {
	return store?.getItem(NAME_KEY) ?? '';
}

export function savePlayerName(name: string, store: StorageLike | null = localStore()) {
	store?.setItem(NAME_KEY, name);
}

export function cleanName(raw: string): string {
	return raw.trim().replace(/\s+/g, ' ').slice(0, MAX_NAME_LENGTH);
}

export function loadLocalSave(store: StorageLike | null = sessionStore()): LocalSave | null {
	if (!store) return null;
	const v = readJson(store.getItem(LOCAL_KEY));
	if (!v || typeof v !== 'object') return null;
	const s = v as Partial<LocalSave>;
	if (typeof s.history !== 'string' || !Array.isArray(s.names)) return null;
	return {
		history: s.history,
		names: s.names.map(String),
		difficulty: s.difficulty ?? 'Standard',
		openHands: typeof s.openHands === 'boolean' ? s.openHands : null
	};
}

export function saveLocalSave(save: LocalSave, store: StorageLike | null = sessionStore()) {
	try {
		store?.setItem(LOCAL_KEY, JSON.stringify(save));
	} catch {
		// Storage full or blocked: the game still works, it just will not survive a reload.
	}
}

export function clearLocalSave(store: StorageLike | null = sessionStore()) {
	store?.removeItem(LOCAL_KEY);
}

export function loadLocalSetup(store: StorageLike | null = sessionStore()): LocalSetup {
	const v = readJson(store?.getItem(SETUP_KEY) ?? null);
	if (!v || typeof v !== 'object') return { ...DEFAULT_LOCAL_SETUP };
	const s = v as Partial<LocalSetup>;
	const players =
		typeof s.players === 'number' && s.players >= 2 && s.players <= 6
			? Math.floor(s.players)
			: DEFAULT_LOCAL_SETUP.players;
	return {
		players,
		difficulty: s.difficulty ?? DEFAULT_LOCAL_SETUP.difficulty,
		openHands: typeof s.openHands === 'boolean' ? s.openHands : null,
		names: Array.isArray(s.names) ? s.names.map(String).slice(0, 6) : []
	};
}

export function saveLocalSetup(setup: LocalSetup, store: StorageLike | null = sessionStore()) {
	store?.setItem(SETUP_KEY, JSON.stringify(setup));
}

/** Seed for a local game: 64 random bits as a decimal string (u64 does not fit a JS number). */
export function randomSeed(): string {
	const words = new Uint32Array(2);
	crypto.getRandomValues(words);
	return ((BigInt(words[0]) << 32n) | BigInt(words[1])).toString();
}
