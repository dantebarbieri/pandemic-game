import { afterEach, describe, expect, it, vi } from 'vitest';
import { RoomWsClient } from '../ws-client';

afterEach(() => {
	vi.unstubAllGlobals();
	vi.useRealTimers();
});

describe('Connectivity', () => {
	it('follows online/offline events and stops listening on request', async () => {
		vi.resetModules();
		vi.stubGlobal('$state', (value: unknown) => value);
		const { Connectivity } = await import('../connectivity.svelte');
		const handlers = new Map<string, () => void>();
		const nav = { onLine: true };
		const env = {
			navigator: nav,
			addEventListener: (t: string, h: () => void) => void handlers.set(t, h),
			removeEventListener: (t: string) => void handlers.delete(t)
		};
		const c = new Connectivity();
		const stop = c.start(env);
		expect(c.online).toBe(true);
		nav.onLine = false;
		handlers.get('offline')?.();
		expect(c.online).toBe(false);
		nav.onLine = true;
		handlers.get('online')?.();
		expect(c.online).toBe(true);
		stop();
		expect(handlers.size).toBe(0);
	});
});

describe('RoomWsClient.send', () => {
	class FakeSocket {
		static OPEN = 1;
		static instances: FakeSocket[] = [];
		readyState = 0;
		sent: string[] = [];
		onopen: (() => void) | null = null;
		onclose: (() => void) | null = null;
		onerror: (() => void) | null = null;
		onmessage: ((e: { data: string }) => void) | null = null;
		constructor() {
			FakeSocket.instances.push(this);
		}
		send(d: string) {
			this.sent.push(d);
		}
		close() {}
	}

	it('refuses frames unless the socket is open and never buffers them', () => {
		vi.useFakeTimers();
		FakeSocket.instances = [];
		vi.stubGlobal('WebSocket', FakeSocket);
		const client = new RoomWsClient({ url: 'ws://x', onMessage: () => {}, heartbeatMs: 0 });
		client.connect();
		const first = FakeSocket.instances[0];

		// Still connecting: refused.
		expect(client.send({ type: 'StartGame' })).toBe(false);

		first.readyState = 1;
		first.onopen?.();
		expect(client.send({ type: 'StartGame' })).toBe(true);
		expect(first.sent).toHaveLength(1);

		// Dropped: refused, and the refused frame is not replayed after the reconnect.
		first.readyState = 3;
		first.onclose?.();
		expect(client.send({ type: 'PlayAgain' })).toBe(false);
		vi.advanceTimersByTime(60_000);
		const second = FakeSocket.instances[1];
		second.readyState = 1;
		second.onopen?.();
		expect(second.sent).toEqual([]);
		client.dispose();
	});
});
