import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { loadMap, loadWasmFromBytes } from '#lib/wasm.ts';
import type { MapCity } from '#lib/play/types.ts';

/** The real 48-city table, read through the same wasm bridge the app uses. */
export async function loadCities(): Promise<MapCity[]> {
	const path = fileURLToPath(new URL('../../pkg/pandemic_wasm_bg.wasm', import.meta.url));
	return loadMap(await loadWasmFromBytes(readFileSync(path)));
}

export const WRAP_PAIRS = [
	['Los Angeles', 'Sydney'],
	['San Francisco', 'Manila'],
	['San Francisco', 'Tokyo']
] as const;
