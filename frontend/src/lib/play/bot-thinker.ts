// Bot moves for local games are chosen in a web worker so a slow bot (the Planner) never blocks
// the page. The worker rebuilds the game from its history, so the choice is the same as playing
// it in place. Without Worker support (tests, very old browsers) the move is chosen inline.

import type { WasmApi } from '#lib/wasm.ts';

export interface DecideRequest {
	history: string;
	seat: number;
	strategy: string;
	bots: boolean[];
}

let worker: Worker | null = null;
let nextId = 0;
const pending = new Map<number, { resolve: (v: string) => void; reject: (e: Error) => void }>();

function getWorker(): Worker {
	if (worker) return worker;
	const w = new Worker(new URL('../replay/sim.worker.ts', import.meta.url), { type: 'module' });
	w.onmessage = (e: MessageEvent<{ id: number; result?: string; error?: string }>) => {
		const p = pending.get(e.data.id);
		if (!p) return;
		pending.delete(e.data.id);
		if (e.data.error !== undefined) p.reject(new Error(e.data.error));
		else p.resolve(e.data.result as string);
	};
	w.onerror = (e) => {
		const err = new Error(e.message || 'The bot worker failed');
		for (const p of pending.values()) p.reject(err);
		pending.clear();
		w.terminate();
		if (worker === w) worker = null;
	};
	worker = w;
	return w;
}

/** Choose one bot move; resolves to decision JSON (`{revision, action, annotation}`). */
export function decideBotMove(wasm: WasmApi, req: DecideRequest): Promise<string> {
	if (typeof Worker === 'undefined') {
		try {
			return Promise.resolve(wasm.bot_decide(req.history, req.seat, req.strategy, JSON.stringify(req.bots)));
		} catch (e) {
			return Promise.reject(e instanceof Error ? e : new Error(String(e)));
		}
	}
	const id = ++nextId;
	return new Promise((resolve, reject) => {
		pending.set(id, { resolve, reject });
		getWorker().postMessage({ id, decide: req });
	});
}