import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { parseSession, SignInNeeded } from '../session';
import { RoomWsClient, type ServerMessage } from '../ws-client';

let sockets: FakeSocket[] = [];

class FakeSocket {
	static OPEN = 1;
	readyState = 1;
	sent: unknown[] = [];
	onopen?: () => void;
	onmessage?: (e: { data: string }) => void;
	onclose?: (e: { code: number }) => void;
	constructor() {
		sockets.push(this);
	}
	send(raw: string) {
		this.sent.push(JSON.parse(raw));
	}
	close() {}
	says(msg: object) {
		this.onmessage?.({ data: JSON.stringify(msg) });
	}
}

const settle = () => new Promise((resolve) => setImmediate(resolve));

describe("opening an account's seat", () => {
	const hello = vi.fn<(renew: boolean) => Promise<string>>();
	const onSignIn = vi.fn();
	let got: ServerMessage[];

	beforeEach(() => {
		sockets = [];
		got = [];
		hello.mockReset();
		onSignIn.mockReset();
		vi.stubGlobal('WebSocket', FakeSocket);
	});
	afterEach(() => vi.unstubAllGlobals());

	const connect = () => {
		const client = new RoomWsClient({ url: 'ws://x', onMessage: (m) => got.push(m), hello, onSignIn, heartbeatMs: 0 });
		client.connect();
		return client;
	};

	it('says hello with a token, and with a fresh one after a refusal', async () => {
		hello.mockImplementation(async (renew) => (renew ? 'fresh' : 'stale'));
		connect();
		await settle();
		sockets[0].onopen?.();
		expect(sockets[0].sent).toEqual([{ type: 'Hello', token: 'stale' }]);
		sockets[0].says({ type: 'Error', code: 'Unauthorized', message: 'no' });
		sockets[0].onclose?.({ code: 4401 });
		await settle();
		sockets[1].onopen?.();
		expect(sockets[1].sent).toEqual([{ type: 'Hello', token: 'fresh' }]);
		sockets[1].says({ type: 'Welcome', player_index: 0 });
		expect(got).toEqual([{ type: 'Welcome', player_index: 0 }]);
		expect(onSignIn).not.toHaveBeenCalled();
	});

	it('asks for a sign-in after a second refusal', async () => {
		hello.mockResolvedValue('bad');
		connect();
		await settle();
		sockets[0].onclose?.({ code: 4401 });
		await settle();
		sockets[1].onclose?.({ code: 4401 });
		await settle();
		expect(onSignIn).toHaveBeenCalledOnce();
		expect(sockets).toHaveLength(2);
	});

	it('asks for a sign-in without a socket when the account is not signed in', async () => {
		hello.mockRejectedValue(new SignInNeeded());
		connect();
		await settle();
		expect(onSignIn).toHaveBeenCalledOnce();
		expect(sockets).toHaveLength(0);
	});

	it('keeps trying while accounts cannot be reached', async () => {
		hello.mockRejectedValueOnce(new Error('network')).mockResolvedValue('jwt');
		const client = connect();
		await settle();
		expect(onSignIn).not.toHaveBeenCalled();
		client.reconnectNow();
		await settle();
		expect(sockets).toHaveLength(1);
		client.dispose();
	});

	it('tries again when the server cannot check the account', async () => {
		vi.useFakeTimers();
		hello.mockResolvedValue('jwt');
		const client = connect();
		await vi.advanceTimersByTimeAsync(0);
		sockets[0].onclose?.({ code: 1013 });
		await vi.advanceTimersByTimeAsync(2000);
		sockets[1].onclose?.({ code: 1013 });
		await vi.advanceTimersByTimeAsync(30_000);
		expect(sockets.length).toBeGreaterThan(2);
		expect(hello).not.toHaveBeenCalledWith(true);
		expect(onSignIn).not.toHaveBeenCalled();
		client.dispose();
		vi.useRealTimers();
	});

	it('is remembered with the seat', () => {
		const seat = { code: 'ABCD', token: '', account: 'ada', role: 'player', index: 0, name: 'Ada' };
		expect(parseSession(JSON.stringify(seat))).toEqual(seat);
	});
});
