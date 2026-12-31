import { cleanRoles } from '#lib/game/role-choice.ts';
import type { Difficulty, Role } from './types';

export type SessionRole = 'player' | 'spectator';

export interface OnlineSession {
	code: string;
	/** The server's token for this seat; empty when it belongs to `account`. */
	token: string;
	/** The account that holds the seat: only signing in to it opens the seat again. */
	account?: string;
	role: SessionRole;
	/** Lobby slot for players, spectator index for spectators. */
	index: number;
	name: string;
	/** Party link this seat came from (`/party/<id>`). */
	party?: string;
	/** Taken over a party link and not yet confirmed by a room connection. */
	unconfirmed?: boolean;
}

/** A seat is kept for an account that is not the one signed in here. */
export class SignInNeeded extends Error {
	constructor() {
		super('Your seat is kept for your account. Sign in to get back to it.');
	}
}

/** What opens a seat the server just gave out: its token, or the account that took it. */
export function seatKey(token: string | undefined, account: string | undefined): Pick<OnlineSession, 'token' | 'account'> {
	return token ? { token } : { token: '', account };
}

/** The seat an account holds in a room; the lobby state corrects the slot once connected. */
export function accountSeat(room: { room_code: string; spectator: boolean }, account: { id: string; name: string }): OnlineSession {
	return {
		code: room.room_code,
		...seatKey(undefined, account.id),
		role: room.spectator ? 'spectator' : 'player',
		index: 0,
		name: account.name
	};
}

export interface LocalSave {
	history: string;
	names: string[];
	difficulty: Difficulty;
	/** Bot strategy per seat, `null` for a human. Missing in older saves (all human). */
	bots?: (string | null)[];
	/** Random id of this game, for its history submission. */
	clientGameId?: string;
	startedAt?: string;
	/** The finished game was already handed to the history queue. */
	reported?: boolean;
}

/** Hands are always public, so there is no hand setting; a stored legacy `openHands` is ignored. */
export interface LocalSetup {
	players: number;
	difficulty: Difficulty;
	names: string[];
	/** Bot strategy per seat (`heuristic`, `rollout`, `planner`), `null` for a human. */
	bots?: (string | null)[];
	/** Role-choice house rule: deal roles from each seat's marks. */
	roleChoice?: boolean;
	/** Roles each seat would accept under the house rule (empty: any). */
	rolePreferences?: Role[][];
}

export const BOT_STRATEGIES = ['heuristic', 'rollout', 'planner'] as const;

/** Keep only known strategy ids; anything else is a human seat. */
export function parseBots(v: unknown): (string | null)[] {
	if (!Array.isArray(v)) return [];
	return v.slice(0, 6).map((b) => ((BOT_STRATEGIES as readonly unknown[]).includes(b) ? (b as string) : null));
}

export const DEFAULT_LOCAL_SETUP: LocalSetup = {
	players: 2,
	difficulty: 'Standard',
	names: [],
	bots: []
};

const SESSION_KEY = 'pandemic:online-session';
const LOCAL_KEY = 'pandemic:local-game';
const SETUP_KEY = 'pandemic:local-setup';
const NAME_KEY = 'pandemic:player-name';

export const MAX_NAME_LENGTH = 24;

export type StorageLike = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;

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
		name: typeof s.name === 'string' ? s.name : '',
		...(typeof s.account === 'string' ? { account: s.account } : {}),
		...(typeof s.party === 'string' ? { party: s.party } : {}),
		...(s.unconfirmed === true ? { unconfirmed: true } : {})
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

/**
 * Seats remembered on this device (localStorage), so a fresh tab or a later visit can offer an
 * explicit "Rejoin". Unlike the per-tab session above, they never reconnect on their own. Kept
 * until the player leaves or forgets the seat, or the room turns out to be gone; there is no
 * separate expiry.
 */
const REMEMBERED_KEY = 'pandemic:remembered-seats';
const MAX_REMEMBERED = 8;

interface RememberedSeat {
	session: OnlineSession;
	at: number;
}

function readRemembered(store: StorageLike | null): RememberedSeat[] {
	const v = readJson(store?.getItem(REMEMBERED_KEY) ?? null);
	if (!Array.isArray(v)) return [];
	const out: RememberedSeat[] = [];
	for (const e of v) {
		if (!e || typeof e !== 'object') continue;
		const session = parseSession(JSON.stringify((e as { session?: unknown }).session ?? null));
		const at = (e as { at?: unknown }).at;
		if (session && typeof at === 'number') out.push({ session, at });
	}
	return out;
}

function writeRemembered(entries: RememberedSeat[], store: StorageLike | null) {
	if (!store) return;
	try {
		if (entries.length === 0) store.removeItem(REMEMBERED_KEY);
		else store.setItem(REMEMBERED_KEY, JSON.stringify(entries));
	} catch {
		// Storage full or blocked: rejoining from another tab is just not offered.
	}
}

/** Remember (or refresh) the seat for its room; one entry per room, newest first. */
export function rememberSeat(session: OnlineSession, store: StorageLike | null = localStore(), now = Date.now()) {
	const rest = readRemembered(store).filter((e) => e.session.code !== session.code);
	writeRemembered([{ session, at: now }, ...rest].slice(0, MAX_REMEMBERED), store);
}

/** The remembered seat for `code`, or the most recent one when no code is given. */
export function rememberedSeat(code?: string, store: StorageLike | null = localStore()): OnlineSession | null {
	const entries = readRemembered(store).sort((a, b) => b.at - a.at);
	const hit = code === undefined ? entries[0] : entries.find((e) => e.session.code === code);
	return hit?.session ?? null;
}

/** A seat this browser keeps for `code` that was taken with just a name: this tab's own, else the device's. */
export function anonymousSeat(
	code: string,
	tab: StorageLike | null = sessionStore(),
	device: StorageLike | null = localStore()
): OnlineSession | null {
	return [loadSession(code, tab), rememberedSeat(code, device)].find((s) => s && !s.account) ?? null;
}

/** Seats this browser holds from a party link: this tab's own first, then the newest. */
export function partySeats(
	party: string,
	tab: StorageLike | null = sessionStore(),
	device: StorageLike | null = localStore()
): OnlineSession[] {
	const own = loadSession(undefined, tab);
	const remembered = readRemembered(device).sort((a, b) => b.at - a.at);
	return [...(own ? [own] : []), ...remembered.map((e) => e.session)].filter((s) => s.party === party);
}

export function forgetSeat(code: string, store: StorageLike | null = localStore()) {
	const entries = readRemembered(store);
	const rest = entries.filter((e) => e.session.code !== code);
	if (rest.length !== entries.length) writeRemembered(rest, store);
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
		bots: parseBots(s.bots),
		...(typeof s.clientGameId === 'string' ? { clientGameId: s.clientGameId } : {}),
		...(typeof s.startedAt === 'string' ? { startedAt: s.startedAt } : {}),
		...(s.reported === true ? { reported: true } : {})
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
		names: Array.isArray(s.names) ? s.names.map(String).slice(0, 6) : [],
		bots: parseBots(s.bots),
		...(s.roleChoice === true ? { roleChoice: true } : {}),
		...(Array.isArray(s.rolePreferences) ? { rolePreferences: s.rolePreferences.slice(0, 6).map(cleanRoles) } : {})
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
