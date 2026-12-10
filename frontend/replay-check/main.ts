// `pnpm replay-check [DIR...]`: the frontend half of the deploy gate (design doc §8.6).
//
// Decodes every replay bundle in the given directories (typically the output of
// `game-admin export-replays`) plus the committed fixtures in `fixtures/replays/`, and
// server-renders the replay viewer's game screen at every step with this build's
// components. Exits 1 if any bundle no longer decodes or any step fails to render.
//
// `--fixture OUT.json` instead writes a fresh bot-played bundle (for new fixtures).

import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { render } from 'svelte/server';
import GameScreen from '#lib/components/GameScreen.svelte';
import type { MapCity } from '#lib/play/types.ts';
import {
	actionSummary,
	batchesUpTo,
	epidemicSteps,
	outcomeText,
	parseBundle,
	turnStarts,
	type ReplayBundle
} from '#lib/replay/bundle.ts';
import { LocalEngine, loadMap, loadWasmFromBytes } from '#lib/wasm.ts';

const WASM = resolve('src/lib/pkg/pandemic_wasm_bg.wasm');
const FIXTURES = resolve('fixtures/replays');

function bundleFiles(dir: string): string[] {
	const out: string[] = [];
	for (const name of readdirSync(dir).sort()) {
		const path = join(dir, name);
		if (statSync(path).isDirectory()) out.push(...bundleFiles(path));
		else if (name.endsWith('.json')) out.push(path);
	}
	return out;
}

function check(raw: string, cities: MapCity[]): number {
	const bundle: ReplayBundle = parseBundle(raw);
	const names = bundle.header.seats.map((s) => s.display_name);
	const city = (id: number) => cities[id]?.name ?? `city ${id}`;
	turnStarts(bundle);
	epidemicSteps(bundle);
	outcomeText(bundle.header.outcome);
	bundle.steps.forEach((step, i) => {
		if (step.action) actionSummary(step.action, city);
		const { body } = render(GameScreen, {
			props: {
				view: step.view_after,
				cities,
				names,
				batches: batchesUpTo(bundle, i),
				lastEvents: step.events,
				onaction: () => {}
			}
		});
		if (body.length === 0) throw new Error(`step ${i} rendered nothing`);
	});
	return bundle.steps.length;
}

function botBundle(wasm: Awaited<ReturnType<typeof loadWasmFromBytes>>, seed: string): ReplayBundle {
	const game = LocalEngine.create(wasm, { players: 2, difficulty: 'Introductory', seed });
	const bots = [true, true];
	for (let i = 0; i < 5000; i++) {
		const seat = game.botToAct(bots);
		if (seat === null) break;
		const r = game.botMove(seat, 'heuristic', bots);
		if (!r.ok) throw new Error(JSON.stringify(r.error));
	}
	const bundle = game.replayBundle([
		{ name: 'Heuristic-PA', bot: 'heuristic' },
		{ name: 'Heuristic-PA', bot: 'heuristic' }
	]);
	game.dispose();
	return bundle;
}

async function main(): Promise<number> {
	const args = process.argv.slice(2);
	const wasm = await loadWasmFromBytes(readFileSync(WASM));
	if (args[0] === '--fixture') {
		if (!args[1]) throw new Error('usage: replay-check --fixture OUT.json');
		writeFileSync(args[1], JSON.stringify(botBundle(wasm, args[2] ?? '7')) + '\n');
		return 0;
	}
	const cities = loadMap(wasm);
	const files = [...args.flatMap((d) => bundleFiles(resolve(d))), ...bundleFiles(FIXTURES)];
	let failed = 0;
	let steps = 0;
	for (const file of files) {
		try {
			steps += check(readFileSync(file, 'utf8'), cities);
		} catch (e) {
			failed++;
			console.error(`FAIL ${file}: ${e instanceof Error ? e.message : String(e)}`);
		}
	}
	console.log(`replay-check: ${files.length} bundles, ${steps} steps rendered, ${failed} failed`);
	return failed === 0 && files.length > 0 ? 0 : 1;
}

main().then(
	(code) => process.exit(code),
	(e: unknown) => {
		console.error(e);
		process.exit(2);
	}
);
