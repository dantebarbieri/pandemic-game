import { BASE } from '#lib/paths.ts';

export interface CreateRoomRequest {
	player_name: string;
	/** Ask for a rated room; needs a signed-in full account and a server with rated rooms on. */
	rated?: boolean;
}
export interface CreateRoomResponse {
	room_code: string;
	/** Missing for an account's seat, which is opened by signing in. */
	session_token?: string;
	player_index: number;
}

export interface JoinRoomRequest {
	player_name: string;
}
export interface JoinRoomResponse {
	/** Missing for an account's seat, which is opened by signing in. */
	session_token?: string;
	player_index: number;
}

/** `POST /api/party/{id}`: the party's room, new when `created`. */
export interface PartyResponse extends CreateRoomResponse {
	created: boolean;
}

export interface SpectateRoomRequest {
	player_name: string;
}
export interface SpectateRoomResponse {
	session_token?: string;
	spectator_index: number;
}

export interface RoomInfoResponse {
	room_code: string;
	players_joined: number;
	max_players: number;
	difficulty: string;
	phase: string;
	rated?: boolean;
}

export interface MetaResponse {
	min_players: number;
	max_players: number;
	difficulties: string[];
	/** Bots the host can seat; missing on older servers. */
	bots?: BotMeta[];
	/** Present when the server is connected to shared accounts. */
	accounts?: AccountsMeta;
}

export interface AccountsMeta {
	rated_rooms: boolean;
}

/** A seat held by the signed-in account (`GET /api/me/rooms`). */
export interface MyRoom {
	room_code: string;
	phase: string;
	spectator: boolean;
	rated: boolean;
}

export interface BotMeta {
	strategy: string;
	version: number;
	label: string;
	account: string | null;
	description: string;
	default: boolean;
}

// This site by default: `/api` below the base path is proxied by nginx in production and by Vite
// in dev.
// `VITE_SERVER_URL` overrides this for unusual deployments.
const viteEnv =
	typeof import.meta !== 'undefined'
		? (import.meta as unknown as { env?: { VITE_SERVER_URL?: string } }).env
		: undefined;

export const DEFAULT_SERVER_URL: string =
	viteEnv?.VITE_SERVER_URL && viteEnv.VITE_SERVER_URL.trim() !== ''
		? viteEnv.VITE_SERVER_URL.trim().replace(/\/+$/, '')
		: typeof window !== 'undefined'
			? `${window.location.origin}${BASE}`
			: 'http://localhost:8080';

/** Thrown for any non-2xx answer; `message` is the server's plain-text body when it sent one. */
export class ApiError extends Error {
	readonly status: number;
	/** The room that refused a party join, which can still be watched. */
	readonly roomCode: string | null;
	constructor(status: number, message: string, roomCode: string | null = null) {
		super(message);
		this.name = 'ApiError';
		this.status = status;
		this.roomCode = roomCode;
	}
}

/** Longest `Retry-After` worth waiting for with a request open, and how often. */
const SHORT_WAIT_S = 2;
const MAX_WAITS = 10;

/** `fetch`, repeated while the server asks for a short wait (503): it has done nothing yet. */
export async function patientFetch(url: string, init: RequestInit, send: typeof fetch = fetch): Promise<Response> {
	for (let waits = 0; ; waits++) {
		const res = await send(url, init);
		const seconds = res.status === 503 ? Number(res.headers.get('retry-after')) : 0;
		if (!(seconds > 0 && seconds <= SHORT_WAIT_S) || waits === MAX_WAITS) return res;
		await new Promise((resolve) => setTimeout(resolve, seconds * 1000));
	}
}

async function rpc<T>(
	method: 'GET' | 'POST',
	path: string,
	body?: unknown,
	base: string = DEFAULT_SERVER_URL,
	auth?: string
): Promise<T> {
	let res: Response;
	const headers: Record<string, string> = {};
	if (body !== undefined) headers['content-type'] = 'application/json';
	if (auth) headers.authorization = `Bearer ${auth}`;
	try {
		res = await patientFetch(`${base}${path}`, {
			method,
			headers,
			body: body !== undefined ? JSON.stringify(body) : undefined
		});
	} catch {
		throw new ApiError(0, 'Could not reach the game server. Check your connection and try again.');
	}
	if (!res.ok) {
		const text = (await res.text().catch(() => '')).trim();
		throw new ApiError(res.status, text || `Request failed (${res.status})`, res.headers.get('x-room-code'));
	}
	return (await res.json()) as T;
}

export function normalizeRoomCode(raw: string): string {
	return raw.trim().toUpperCase().replace(/[^A-Z0-9]/g, '');
}

/** `auth` is an accounts game token; it binds the seat to the signed-in account. */
export function createRoom(req: CreateRoomRequest, base?: string, auth?: string) {
	return rpc<CreateRoomResponse>('POST', '/api/rooms', req, base, auth);
}

export function joinRoom(code: string, req: JoinRoomRequest, base?: string, auth?: string) {
	return rpc<JoinRoomResponse>('POST', `/api/rooms/${encodeURIComponent(code)}/join`, req, base, auth);
}

/** Join the party's room, or open one if it has none. */
export function openParty(party: string, req: JoinRoomRequest, base?: string, auth?: string) {
	return rpc<PartyResponse>('POST', `/api/party/${encodeURIComponent(party)}`, req, base, auth);
}

/**
 * Whether the server still knows this seat's token. The socket URL answers a plain GET with 401,
 * 403 or 404 when it does not, and otherwise only complains about the missing upgrade.
 */
export async function seatExists(code: string, token: string, base: string = DEFAULT_SERVER_URL): Promise<boolean> {
	let res: Response;
	try {
		res = await fetch(wsUrl(base, code, token).replace(/^ws/, 'http'));
	} catch {
		throw new ApiError(0, 'Could not reach the game server. Check your connection and try again.');
	}
	if (res.status >= 500) throw new ApiError(res.status, `Request failed (${res.status})`);
	return ![401, 403, 404].includes(res.status);
}

export function spectateRoom(code: string, req: SpectateRoomRequest, base?: string, auth?: string) {
	return rpc<SpectateRoomResponse>(
		'POST',
		`/api/rooms/${encodeURIComponent(code)}/spectate`,
		req,
		base,
		auth
	);
}

/** Rooms where the signed-in account holds a seat. */
export function myRooms(auth: string, base?: string) {
	return rpc<MyRoom[]>('GET', '/api/me/rooms', undefined, base, auth);
}

export function roomInfo(code: string, base?: string) {
	return rpc<RoomInfoResponse>('GET', `/api/rooms/${encodeURIComponent(code)}`, undefined, base);
}

export function meta(base?: string) {
	return rpc<MetaResponse>('GET', '/api/meta', undefined, base);
}

/** WebSocket URL for a room; `base` may be http(s) or ws(s). Without a token the socket starts with `Hello`. */
export function wsUrl(base: string, code: string, token?: string): string {
	const wsBase = base.replace(/^http/, 'ws');
	const url = `${wsBase}/api/rooms/${encodeURIComponent(code)}/ws`;
	return token ? `${url}?token=${encodeURIComponent(token)}` : url;
}
