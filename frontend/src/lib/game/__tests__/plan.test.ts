import { describe, expect, it } from 'vitest';
import { groupLegal } from '../actions';
import { describeStep } from '../describe';
import { describeEvent, type LogContext } from '../log';
import { commitLockCleared, planControls, REASON } from '../plan';
import type { PlanView, PlayerAction, PlayerView } from '#lib/play/types.ts';

const ctx: LogContext = {
	city: (id) => ['Atlanta', 'Paris', 'Tokyo'][id] ?? `city ${id}`,
	seat: (s) => ['Ana', 'Ben', 'Cy'][s] ?? `Player ${s + 1}`
};

const drive: PlayerAction = { type: 'Move', target: 0, mv: { type: 'Drive', to: 1 } };

function view(over: Record<string, unknown> = {}, plan: Partial<PlanView> = {}): PlayerView {
	return {
		viewer: 0,
		turn: 0,
		turn_number: 3,
		waiting: { type: 'Actions' },
		victory_pending: false,
		plan: { undoable: 0, barrier: null, next_undo: null, ...plan },
		...over
	} as unknown as PlayerView;
}

const controls = (v: PlayerView, legal: PlayerAction[], committing = false) =>
	planControls(v, groupLegal(legal), ctx, committing);

describe('groupLegal planning flags', () => {
	it('reads Undo, Reset and End turn from the legal list', () => {
		const g = groupLegal([{ type: 'Undo' }, { type: 'Reset' }, { type: 'EndActions' }]);
		expect([g.canUndo, g.canReset, g.canEnd]).toEqual([true, true, true]);
		const none = groupLegal([drive]);
		expect([none.canUndo, none.canReset, none.canEnd]).toEqual([false, false, false]);
	});
});

describe('planControls', () => {
	it('offers everything mid-plan and names the step Undo reverses', () => {
		const v = view({}, { undoable: 1, next_undo: { actor: 0, action: drive } });
		const c = controls(v, [{ type: 'Undo' }, { type: 'Reset' }, { type: 'EndActions' }]);
		expect(c.show).toBe(true);
		expect(c.undoReason).toBeNull();
		expect(c.resetReason).toBeNull();
		expect(c.undoLabel).toMatch(/^Undo: Ana /);
		expect(c.undoLabel).toContain('Paris');
		expect(c.endLabel).toBe('End turn');
		expect(c.resetLabel).toBe('Reset to start of turn');
	});

	it('explains each unavailable case', () => {
		expect(controls(view(), [{ type: 'EndActions' }]).undoReason).toBe(REASON.nothingToUndo);
		const locked = view({}, { barrier: { actor: 0, kind: 'Forecast' } });
		const l = controls(locked, [{ type: 'EndActions' }]);
		expect(l.undoReason).toBe(REASON.locked);
		expect(l.resetLabel).toBe('Reset to after Forecast');
		expect(l.barrierNote).toMatch(/locked/);
		expect(controls(view({ waiting: { type: 'Respond' } }, { undoable: 1 }), []).undoReason).toBe(REASON.pending);
		expect(controls(view({ waiting: { type: 'Forecast' } }, { undoable: 1 }), []).undoReason).toBe(REASON.forecast);
		const other = view({ viewer: 1 }, { undoable: 1 });
		expect(controls(other, []).undoReason).toBe(REASON.notYourStep);
		expect(controls(other, []).resetReason).toBe(REASON.notYourTurn);
	});

	it('is the claim-victory state when all cures are found', () => {
		const c = controls(view({ victory_pending: true }, { undoable: 1 }), [{ type: 'EndActions' }]);
		expect(c.victory).toBe(true);
		expect(c.endLabel).toBe('Claim victory');
	});

	it('locks everything while committing, whatever legal says', () => {
		const v = view({}, { undoable: 1 });
		const c = controls(v, [{ type: 'Undo' }, { type: 'Reset' }, { type: 'EndActions' }], true);
		expect(c.canEnd).toBe(false);
		expect(c.undoReason).toBe(REASON.committed);
		expect(c.resetReason).toBe(REASON.committed);
		expect(c.show).toBe(true);
	});

	it('hides for spectators and finished games', () => {
		expect(controls(view({ viewer: null }), []).show).toBe(false);
		expect(controls(view({ waiting: { type: 'Finished', outcome: 'Won' } }), []).show).toBe(false);
	});
});

describe('commitLockCleared', () => {
	const end = groupLegal([{ type: 'EndActions' }]);
	const after = groupLegal([]);
	const before = view();
	const lock = { view: before, turn: 3 };

	it('holds while the animations still run on the new state', () => {
		expect(commitLockCleared(lock, view({ turn_number: 4 }), after, true)).toBe(false);
	});
	it('lifts once the new state is in and the animations are done', () => {
		expect(commitLockCleared(lock, view({ turn_number: 4 }), after, false)).toBe(true);
	});
	it('lifts when the commit was refused and a fresh view arrived', () => {
		expect(commitLockCleared(lock, view(), end, false)).toBe(true);
	});
	it('stays locked on the same unchanged view even if the animations are idle', () => {
		expect(commitLockCleared(lock, before, end, false)).toBe(false);
	});
});

describe('plan wording', () => {
	it('describes a step in the past tense, with an empty Forecast order', () => {
		expect(describeStep(drive, ctx, 0)).toMatch(/Paris/);
		expect(describeStep({ type: 'ForecastOrder', order: [] }, ctx, 0)).toBeTruthy();
	});
	it('logs undo and reset', () => {
		const undone = describeEvent({ type: 'PlanUndone', by: 0, actor: 1, action: drive }, ctx);
		expect(undone.text).toMatch(/^Ben took back: /);
		expect(undone.text).toContain('Ana');
		const reset = describeEvent({ type: 'PlanReset', by: 0, steps: 3, barrier: null }, ctx);
		expect(reset.text).toContain('3 steps');
	});
});
