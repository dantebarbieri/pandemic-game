// Runs bot-only games and single bot decisions off the main thread.
// In: { id, spec: SimSpec, replay?: boolean } plays a whole game; the result is its summary, or
// with `replay` its annotated replay bundle. In: { id, decide: DecideRequest } chooses one move
// for a local game; the result is the decision JSON for `LocalEngine.applyBot`.
// Out: { id, result } or { id, error }.

import init, { bot_decide, simulate, simulate_replay } from '#lib/pkg/pandemic_wasm.js';
import type { DecideRequest } from '#lib/play/bot-thinker.ts';

const ready = init();

self.onmessage = async (e: MessageEvent<{ id: number; spec?: unknown; replay?: boolean; decide?: DecideRequest }>) => {
	const { id, spec, replay, decide } = e.data;
	try {
		await ready;
		if (decide) {
			const result = bot_decide(decide.history, decide.seat, decide.strategy, JSON.stringify(decide.bots));
			self.postMessage({ id, result });
			return;
		}
		const run = replay ? simulate_replay : simulate;
		const result: unknown = JSON.parse(run(JSON.stringify(spec)));
		self.postMessage({ id, result });
	} catch (err) {
		self.postMessage({ id, error: err instanceof Error ? err.message : String(err) });
	}
};