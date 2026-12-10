// Runs bot-only games off the main thread for the simulator page.
// In: { id, spec: SimSpec }. Out: { id, result } or { id, error }.

import init, { simulate } from '#lib/pkg/pandemic_wasm.js';

const ready = init();

self.onmessage = async (e: MessageEvent<{ id: number; spec: unknown }>) => {
	const { id, spec } = e.data;
	try {
		await ready;
		const result: unknown = JSON.parse(simulate(JSON.stringify(spec)));
		self.postMessage({ id, result });
	} catch (err) {
		self.postMessage({ id, error: err instanceof Error ? err.message : String(err) });
	}
};
