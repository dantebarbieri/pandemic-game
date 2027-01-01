import { loadWasm } from '#lib/wasm.ts';

self.onmessage = async ({ data }: MessageEvent<string>) => {
	try {
		const wasm = await loadWasm();
		self.postMessage(JSON.parse(wasm.review(data)));
	} catch {
		self.postMessage(null);
	}
};
