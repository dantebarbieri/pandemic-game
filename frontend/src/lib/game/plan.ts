// Turn planning controls: what Undo, Reset and End turn offer, and why a button is unavailable.
// Everything derives from the latest authoritative view (never from animation-delayed state).

import type { LegalGroups } from '#lib/game/actions.ts';
import { describeStep } from '#lib/game/describe.ts';
import type { LogContext } from '#lib/game/log.ts';
import type { PlayerView } from '#lib/play/types.ts';

export const REASON = {
	nothingToUndo: 'Nothing to undo yet.',
	nothingToReset: 'Nothing to reset yet.',
	locked: 'The Forecast revealed hidden cards, so earlier steps are locked.',
	pending: 'Answer or withdraw the pending request first.',
	forecast: 'Waiting for the Forecast cards to be put back in order.',
	committed: 'The turn is committed.',
	notYourStep: 'Only the player whose turn it is, or whoever made the newest step, can take it back.',
	notYourTurn: 'Only the player whose turn it is can reset the turn.'
} as const;

export interface PlanControls {
	/** Show the planning panel at all. */
	show: boolean;
	/** All four cures are found and the win is waiting to be claimed. */
	victory: boolean;
	canEnd: boolean;
	endLabel: string;
	undoLabel: string;
	undoReason: string | null;
	resetLabel: string;
	resetReason: string | null;
	/** One line about locked earlier steps, when a reveal set a barrier. */
	barrierNote: string | null;
	committing: boolean;
}

export function planControls(
	view: PlayerView,
	groups: LegalGroups,
	ctx: LogContext,
	committing: boolean
): PlanControls {
	const w = view.waiting;
	const planning =
		w.type === 'Actions' ||
		w.type === 'Respond' ||
		w.type === 'Forecast' ||
		(w.type === 'Discard' && view.plan.undoable > 0);
	const show = view.viewer !== null && w.type !== 'Finished' && (planning || committing);
	const barrier = view.plan.barrier;
	const next = view.plan.next_undo;
	const nothing = (idle: string) => (barrier ? REASON.locked : idle);

	let undoReason: string | null = null;
	let resetReason: string | null = null;
	if (committing) {
		undoReason = resetReason = REASON.committed;
	} else {
		if (!groups.canUndo) {
			undoReason =
				w.type === 'Respond'
					? REASON.pending
					: w.type === 'Forecast'
						? REASON.forecast
						: view.plan.undoable === 0
							? nothing(REASON.nothingToUndo)
							: REASON.notYourStep;
		}
		if (!groups.canReset) {
			resetReason =
				w.type === 'Respond'
					? REASON.pending
					: w.type === 'Forecast'
						? REASON.forecast
						: view.viewer !== view.turn
							? REASON.notYourTurn
							: nothing(REASON.nothingToReset);
		}
	}

	return {
		show,
		victory: view.victory_pending,
		canEnd: groups.canEnd && !committing,
		endLabel: view.victory_pending ? 'Claim victory' : 'End turn',
		undoLabel: next
			? `Undo: ${ctx.seat(next.actor)} ${describeStep(next.action, ctx, next.actor)}`
			: 'Undo',
		undoReason,
		resetLabel: barrier ? 'Reset to after Forecast' : 'Reset to start of turn',
		resetReason,
		barrierNote: barrier
			? `Earlier steps are locked: the Forecast showed hidden cards, so ${ctx.seat(barrier.actor)}\u2019s plan can only go back to just after it.`
			: null,
		committing
	};
}

/** The identity of a commit, so the lock knows when the board has really moved on. */
export interface CommitLock {
	view: PlayerView;
	turn: number;
}

/**
 * The commit lock stays until the commit is visible everywhere: the new state has arrived AND the
 * draw/epidemic/infection animations are done. If the board is still in the same turn with
 * End turn legal, the commit was refused or the view was resynced, so the lock lifts at once.
 */
export function commitLockCleared(
	lock: CommitLock,
	view: PlayerView,
	groups: LegalGroups,
	fxBusy: boolean
): boolean {
	const sameTurn = view.turn_number === lock.turn;
	if (sameTurn && groups.canEnd) return view !== lock.view;
	return !fxBusy;
}
