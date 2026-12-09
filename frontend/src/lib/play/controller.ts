import type { LogBatch } from '#lib/game/log.ts';
import type { GameEvent, PlayerAction, PlayerView } from './types';

/** What the game screen needs from either controller. */
export interface GameSource {
	readonly view: PlayerView | null;
	readonly names: readonly string[];
	readonly batches: readonly LogBatch[];
	readonly lastEvents: readonly GameEvent[];
	submit(action: PlayerAction): void;
}
