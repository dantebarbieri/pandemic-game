export interface CreateRoomRequest {
	player_name: string;
	/** Ask for a rated room; needs a signed-in full account and a server with rated rooms on. */
	rated?: boolean;
}
export interface CreateRoomResponse {
	room_code: string;
	session_token: string;
	player_index: number;
}

export interface JoinRoomRequest {
	player_name: string;
}
export interface JoinRoomResponse {
	session_token: string;
	player_index: number;
}

export interface SpectateRoomRequest {
	player_name: string;
}
export interface SpectateRoomResponse {
	session_token: string;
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
	/** Browser-facing accounts origin for sign-in. */
	public_url: string;
	rated_rooms: boolean;
}

/** A seat held by the signed-in account (`GET /api/me/rooms`). */
export interface MyRoom {
	room_code: string;
	session_token: string;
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

// Same-origin by default: nginx proxies `/api` in production and Vite proxies it in dev.
// `VITE_SERVER_URL` overrides this for unusual deployments.
const viteEnv =
	typeof import.meta !== 'undefined'
		? (import.meta as unknown as { env?: { VITE_SERVER_URL?: string } }).env
		: undefined;

export const DEFAULT_SERVER_URL: string =
	viteEnv?.VITE_SERVER_URL && viteEnv.VITE_SERVER_URL.trim() !== ''
		? viteEnv.VITE_SERVER_URL.trim().replace(/\/+$/, '')
		: typeof window !== 'undefined'
			? window.location.origin
			: 'http://localhost:8080';

/** Thrown for any non-2xx answer; `message` is the server's plain-text body when it sent one. */
export class ApiError extends Error {
	readonly status: number;
	constructor(status: number, message: string) {
		super(message);
		this.name = 'ApiError';
		this.status = status;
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
		res = await fetch(`${base}${path}`, {
			method,
			headers,
			body: body !== undefined ? JSON.stringify(body) : undefined
		});
	} catch {
		throw new ApiError(0, 'Could not reach the game server. Check your connection and try again.');
	}
	if (!res.ok) {
		const text = (await res.text().catch(() => '')).trim();
		throw new ApiError(res.status, text || `Request failed (${res.status})`);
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

export function spectateRoom(code: string, req: SpectateRoomRequest, base?: string, auth?: string) {
	return rpc<SpectateRoomResponse>(
		'POST',
		`/api/rooms/${encodeURIComponent(code)}/spectate`,
		req,
		base,
		auth
	);
}

/** Rooms where the signed-in account holds a seat, with a token to reconnect on this device. */
export function myRooms(auth: string, base?: string) {
	return rpc<MyRoom[]>('GET', '/api/me/rooms', undefined, base, auth);
}

export function roomInfo(code: string, base?: string) {
	return rpc<RoomInfoResponse>('GET', `/api/rooms/${encodeURIComponent(code)}`, undefined, base);
}

export function meta(base?: string) {
	return rpc<MetaResponse>('GET', '/api/meta', undefined, base);
}

/** WebSocket URL for a room; `base` may be http(s) or ws(s). */
export function wsUrl(base: string, code: string, token: string): string {
	const wsBase = base.replace(/^http/, 'ws');
	return `${wsBase}/api/rooms/${encodeURIComponent(code)}/ws?token=${encodeURIComponent(token)}`;
}
