import { listBots, loadWasm } from '#lib/wasm.ts';
import { describeBot, type BotInfoText, type BotText } from './bot-names.ts';

/** The bot playing a seat. */
export interface SeatBot {
	/** Strategy id, or `null` when it was not recorded. */
	strategy: string | null;
	/** It plays for a person who is away and may come back. */
	standIn?: boolean;
}

let known = $state.raw<Record<string, BotText>>({});
let loaded = false;

/** Add bots to the known ones, e.g. the list a server offers. */
export function rememberBots(bots: readonly BotText[]) {
	known = { ...known, ...Object.fromEntries(bots.map((b) => [b.strategy, b])) };
}

/** Learn the engine's own bots once; without them a bot still has its label. */
export async function loadBotInfo(): Promise<void> {
	if (loaded) return;
	try {
		const bots = listBots(await loadWasm());
		if (!loaded) known = { ...Object.fromEntries(bots.map((b) => [b.strategy, b])), ...known };
		loaded = true;
	} catch {
		// The game reports a rules engine that cannot load.
	}
}

/** Label, title and playing style of a strategy; fills in once the bot lists are here. */
export function botInfo(strategy: string): BotInfoText {
	return describeBot(strategy, known[strategy]);
}
