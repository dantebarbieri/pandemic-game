// Runs bot-only games off the main thread for the simulator and the replay viewer.
// In: { id, spec: SimSpec, replay?: boolean }. Out: { id, result } or { id, error };
// with `replay` the result is the game's annotated replay bundle instead of its summary.

import init, { simulate, simulate_replay } from '#lib/pkg/pandemic_wasm.js';

const ready = init();

self.onmessage = async (e: MessageEvent<{ id: number; spec: unknown; replay?: boolean }>) => {
	const { id, spec, replay } = e.data;
	try {
		await ready;
		const run = replay ? simulate_replay : simulate;
		const result: unknown = JSON.parse(run(JSON.stringify(spec)));
		self.postMessage({ id, result });
	} catch (err) {
		self.postMessage({ id, error: err instanceof Error ? err.message : String(err) });
	}
};
