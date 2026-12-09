//! Turn planning: the undoable history of the action phase.
//!
//! Everything a team does in [`Step::Actions`](crate::state::Step) is a *plan*
//! until somebody explicitly commits with `EndActions`. While planning, every
//! step keeps a full copy of the state taken right before it ran, so `Undo` and
//! `Reset` restore *every* field (pawns, hands, discards, cubes, supply, stations,
//! cures, counters, flags, deck contents and order, RNG) and nothing can be
//! forgotten when new state fields appear. Snapshots never contain a live
//! `pending` request and have their own `plan` emptied.
//!
//! # Information-barrier audit
//!
//! An action is a barrier when it exposes hidden *game* information (deck
//! contents or order, the seed) that some seat could not see before, because
//! undoing it would then let the team peek for free. Everything that can happen
//! in the action phase:
//!
//! * **Forecast** (from a hand or a Contingency Planner's slot) reveals the top
//!   infection cards. It is the only barrier: the history is cleared, the barrier
//!   is recorded, the Forecast itself is never undone and `ForecastOrder` is
//!   never a step. `Reset` afterwards restores the state right after the order.
//! * Movement, building, treating, Share Knowledge, curing, taking an event
//!   (from the public discard), Airlift, Government Grant, One Quiet Night and
//!   Resilient Population (chosen from the public infection discard) read no deck
//!   and consume no RNG, so they reveal nothing and are plain steps.
//! * Cards a player spends or passes (flight discards, station cards, cure cards,
//!   a card given by Share Knowledge, a hand-limit discard after receiving one,
//!   an event they play) are announced as part of the plan, by the card's owner
//!   or with the owner's consent. That is voluntary disclosure by a participant,
//!   not hidden game information, so it is not a barrier, whichever seat does it
//!   (teammate events included). The user confirmed this policy: hands count as
//!   effectively public, so only deck reveals lock earlier steps, in either hand
//!   mode (`docs/rules-trace.md`). Do not turn card plays into barriers without a
//!   new decision.
//! * Draws, epidemics and infections only happen after the commit, which is the
//!   barrier of last resort: after `EndActions` the plan is empty and `Undo` and
//!   `Reset` are rejected because the step is no longer the action phase.
//!
//! Consent flows (Share Knowledge, a Dispatcher moving another pawn, Airlift of
//! another pawn) keep the pre-request state in `staged`; `Approve` turns it into
//! ONE step and `Decline`/`CancelRequest` drop it, so no snapshot can ever
//! resurrect an approval request.

use serde::{Deserialize, Serialize};

use crate::action::PlayerAction;
use crate::state::GameState;
use crate::types::PlayerId;

/// Why earlier steps were locked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BarrierKind {
    /// A Forecast revealed the top of the infection deck.
    Forecast,
}

/// A reveal that locked every earlier step of the current plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanBarrier {
    pub actor: PlayerId,
    pub kind: BarrierKind,
}

/// One undoable step: who did what, and the full state right before it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanStep {
    pub actor: PlayerId,
    pub action: PlayerAction,
    pub(crate) before: Box<GameState>,
}

/// The planning history of the current action phase. Never sent to clients.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    /// Oldest first.
    pub(crate) snapshots: Vec<PlanStep>,
    pub(crate) barrier: Option<PlanBarrier>,
    /// Pre-request state while a consent request is pending.
    pub(crate) staged: Option<Box<GameState>>,
}

impl Plan {
    pub fn len(&self) -> usize {
        self.snapshots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.snapshots.is_empty()
    }

    pub fn barrier(&self) -> Option<PlanBarrier> {
        self.barrier
    }

    pub fn has_staged(&self) -> bool {
        self.staged.is_some()
    }

    /// The newest step: what the next `Undo` would reverse.
    pub fn last(&self) -> Option<(PlayerId, &PlayerAction)> {
        self.snapshots.last().map(|s| (s.actor, &s.action))
    }
}

/// What the next `Undo` would reverse. Already public through `ActionApplied`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextUndo {
    pub actor: PlayerId,
    pub action: PlayerAction,
}

/// The public, derived summary of the plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanView {
    pub undoable: usize,
    pub barrier: Option<PlanBarrier>,
    pub next_undo: Option<NextUndo>,
}

impl GameState {
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    pub fn plan_view(&self) -> PlanView {
        PlanView {
            undoable: self.plan.len(),
            barrier: self.plan.barrier,
            next_undo: self.plan.last().map(|(actor, action)| NextUndo {
                actor,
                action: action.clone(),
            }),
        }
    }

    /// All four diseases are cured but the team has not committed the win yet.
    pub fn victory_pending(&self) -> bool {
        self.outcome.is_none() && self.cures.iter().all(|c| c.is_cured())
    }

    /// A copy of the state without its plan, for use as a snapshot.
    fn snapshot(&mut self) -> Box<GameState> {
        let plan = std::mem::take(&mut self.plan);
        let copy = self.clone();
        self.plan = plan;
        Box::new(copy)
    }

    /// Record the plan bookkeeping for an already-validated action, before it runs.
    pub(crate) fn plan_record(&mut self, actor: PlayerId, action: &PlayerAction) {
        use crate::action::{EventPlay, PlayerAction as A};
        match action {
            A::EndActions => self.plan = Plan::default(),
            A::Approve => {
                if let (Some(before), Some(req)) = (self.plan.staged.take(), &self.pending) {
                    self.plan.snapshots.push(PlanStep {
                        actor: req.requester,
                        action: req.action.clone(),
                        before,
                    });
                }
            }
            A::Decline | A::CancelRequest => self.plan.staged = None,
            _ if self.step != crate::state::Step::Actions => {}
            A::ForecastOrder { .. } | A::PassWindow | A::Undo | A::Reset => {}
            A::PlayEvent {
                play: EventPlay::Forecast,
                ..
            } => {
                self.plan.snapshots.clear();
                self.plan.staged = None;
                self.plan.barrier = Some(PlanBarrier {
                    actor,
                    kind: BarrierKind::Forecast,
                });
            }
            other => {
                let before = self.snapshot();
                if self.consent_from(actor, other).is_some() {
                    self.plan.staged = Some(before);
                } else {
                    self.plan.snapshots.push(PlanStep {
                        actor,
                        action: other.clone(),
                        before,
                    });
                }
            }
        }
    }

    /// Reverse the newest step. Assumes `check` passed.
    pub(crate) fn plan_undo(&mut self, by: PlayerId, events: &mut Vec<crate::action::GameEvent>) {
        let Some(step) = self.plan.snapshots.pop() else {
            return;
        };
        let plan = Plan {
            snapshots: std::mem::take(&mut self.plan.snapshots),
            barrier: self.plan.barrier,
            staged: None,
        };
        *self = *step.before;
        self.plan = plan;
        events.push(crate::action::GameEvent::PlanUndone {
            by,
            actor: step.actor,
            action: step.action,
        });
    }

    /// Restore the oldest remaining snapshot. Assumes `check` passed.
    pub(crate) fn plan_reset(&mut self, by: PlayerId, events: &mut Vec<crate::action::GameEvent>) {
        let mut steps = std::mem::take(&mut self.plan.snapshots);
        let count = steps.len();
        if count == 0 {
            return;
        }
        let first = steps.remove(0);
        let barrier = self.plan.barrier;
        *self = *first.before;
        self.plan = Plan {
            snapshots: Vec::new(),
            barrier,
            staged: None,
        };
        events.push(crate::action::GameEvent::PlanReset {
            by,
            steps: count,
            barrier,
        });
    }
}
