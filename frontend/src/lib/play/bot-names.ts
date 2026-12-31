import { defaultSeatName } from './seating.ts';

/** Friendly bot names, given out in this order. The server has the same list (`bot_names.rs`). */
export const BOT_NAMES = [
	'Mia', 'Leo', 'Zoe', 'Max', 'Eva', 'Sam', 'Ivy', 'Kai', 'Ben', 'Ana', 'Theo', 'Nia', 'Finn', 'Lily', 'Omar', 'Ruby'
] as const;

const BOT_LABELS: Record<string, string> = {
	heuristic: 'Heuristic bot',
	rollout: 'Rollout bot',
	planner: 'Planner bot'
};

/** Bots that can be seated in a local game, as `[strategy id, label]`. */
export const LOCAL_BOTS = Object.entries(BOT_LABELS);

/** What the rules engine or the server says about a bot. */
export interface BotText {
	strategy: string;
	label: string;
	description?: string;
}

export interface BotInfoText {
	/** "Planner" */
	label: string;
	/** "Planner bot" */
	title: string;
	/** One sentence on how it plays, or empty. */
	how: string;
}

/** What to show about a strategy, with or without the engine's or server's word on it. */
export function describeBot(strategy: string, bot?: BotText): BotInfoText {
	const title = bot ? `${bot.label} bot` : (BOT_LABELS[strategy] ?? `${strategy} bot`);
	const text = bot?.description ?? '';
	return {
		label: title.replace(/ bot$/, ''),
		title,
		how: /^.*?[.!?](?=\s|$)/s.exec(text)?.[0] ?? text
	};
}

/** The first name not in `taken` (lower case); numbered ("Mia 2") once all are used. */
function pickBotName(taken: ReadonlySet<string>): string {
	for (let round = 1; ; round++) {
		for (const name of BOT_NAMES) {
			const candidate = round === 1 ? name : `${name} ${round}`;
			if (!taken.has(candidate.toLowerCase())) return candidate;
		}
	}
}

/** Names for `count` seats: typed names stay, unnamed bots get a free friendly name. */
export function fillSeatNames(
	given: readonly string[],
	bots: readonly (string | null)[] | undefined,
	count: number
): string[] {
	const names = Array.from({ length: count }, (_, i) => given[i]?.trim() || (bots?.[i] ? '' : defaultSeatName(i)));
	const taken = new Set(names.map((n) => n.toLowerCase()));
	return names.map((name) => {
		if (name) return name;
		const picked = pickBotName(taken);
		taken.add(picked.toLowerCase());
		return picked;
	});
}
