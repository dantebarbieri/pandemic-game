//! Pure validation: `check` never mutates, so it also powers `legal_actions`.

use crate::action::*;
use crate::state::*;
use crate::types::*;

fn err(kind: ErrorKind, msg: impl Into<String>) -> RuleError {
    RuleError::new(kind, msg)
}

impl GameState {
    /// Whether `actor` may submit `action` right now.
    pub fn check(&self, actor: PlayerId, action: &PlayerAction) -> Result<(), RuleError> {
        if self.outcome.is_some() {
            return Err(err(ErrorKind::GameOver, "the game is over"));
        }
        if actor >= self.players.len() {
            return Err(err(ErrorKind::UnknownPlayer, "no such player"));
        }

        if let Some(req) = &self.pending {
            return match action {
                PlayerAction::Approve if actor == req.responder => {
                    self.check_underlying(req.requester, &req.action)
                }
                PlayerAction::Decline if actor == req.responder => Ok(()),
                PlayerAction::CancelRequest if actor == req.requester => Ok(()),
                PlayerAction::Approve | PlayerAction::Decline | PlayerAction::CancelRequest => {
                    Err(err(
                        ErrorKind::NotYourTurn,
                        "this request is not yours to answer",
                    ))
                }
                _ => Err(err(
                    ErrorKind::WrongPhase,
                    "waiting for a player to answer a request",
                )),
            };
        }
        if matches!(
            action,
            PlayerAction::Approve | PlayerAction::Decline | PlayerAction::CancelRequest
        ) {
            return Err(err(ErrorKind::WrongPhase, "there is no pending request"));
        }

        if let Some(forecast) = &self.forecast {
            return match action {
                PlayerAction::ForecastOrder { order } if actor == forecast.player => {
                    let mut expected = forecast.cards.clone();
                    let mut got = order.clone();
                    expected.sort();
                    got.sort();
                    if expected == got {
                        Ok(())
                    } else {
                        Err(RuleError::illegal(
                            "the order must use exactly the cards that were revealed",
                        ))
                    }
                }
                PlayerAction::ForecastOrder { .. } => Err(err(
                    ErrorKind::NotYourTurn,
                    "another player is rearranging cards",
                )),
                _ => Err(err(
                    ErrorKind::WrongPhase,
                    "waiting for the Forecast to be ordered",
                )),
            };
        }

        match action {
            PlayerAction::ForecastOrder { .. } => {
                Err(err(ErrorKind::WrongPhase, "no Forecast is in progress"))
            }
            PlayerAction::PlayEvent { play, source } => self.check_event(actor, play, *source),
            PlayerAction::Discard { card } => {
                if self.forced_discard != Some(actor) {
                    return Err(err(ErrorKind::WrongPhase, "you do not have to discard"));
                }
                if *card == PlayerCard::Epidemic || !self.players[actor].hand.contains(card) {
                    return Err(err(ErrorKind::MissingCard, "that card is not in your hand"));
                }
                Ok(())
            }
            PlayerAction::PassWindow => match &self.window {
                Some(w) if w.awaiting.contains(&actor) => Ok(()),
                _ => Err(err(ErrorKind::WrongPhase, "there is nothing to pass on")),
            },
            PlayerAction::Undo | PlayerAction::Reset => self.check_plan(actor, action),
            _ => self.check_turn_action(actor, action, false),
        }
    }

    /// Undo / Reset: only while planning in the action phase.
    fn check_plan(&self, actor: PlayerId, action: &PlayerAction) -> Result<(), RuleError> {
        if self.step != Step::Actions || self.window.is_some() {
            return Err(err(
                ErrorKind::WrongPhase,
                "the turn is committed: nothing can be taken back",
            ));
        }
        let is_undo = matches!(action, PlayerAction::Undo);
        let newest_actor = self.plan.last().map(|(a, _)| a);
        let allowed = actor == self.turn || (is_undo && newest_actor == Some(actor));
        if !allowed {
            return Err(err(
                ErrorKind::NotYourTurn,
                if is_undo {
                    "only the active player or the author of the newest step can undo"
                } else {
                    "only the active player can reset"
                },
            ));
        }
        if self.plan.is_empty() {
            return Err(RuleError::illegal(if is_undo {
                "nothing to undo"
            } else {
                "nothing to reset"
            }));
        }
        Ok(())
    }

    /// Validate the action stored in a pending request as if it were submitted now.
    /// Ownership of a card held by another player is always checked here: this is
    /// the giver's own answer, so it reveals nothing they do not already know.
    fn check_underlying(&self, actor: PlayerId, action: &PlayerAction) -> Result<(), RuleError> {
        match action {
            PlayerAction::PlayEvent { play, source } => self.check_event(actor, play, *source),
            other => self.check_turn_action(actor, other, true),
        }
    }

    /// `strict` forces the giver-owns-the-card test of Share Knowledge even when a
    /// private-hands game would otherwise not read another player's hand.
    fn check_turn_action(
        &self,
        actor: PlayerId,
        action: &PlayerAction,
        strict: bool,
    ) -> Result<(), RuleError> {
        if self.forced_discard.is_some() {
            return Err(err(ErrorKind::WrongPhase, "a player must discard first"));
        }
        if self.window.is_some() {
            return Err(err(ErrorKind::WrongPhase, "an event window is open"));
        }
        if self.step != Step::Actions {
            return Err(err(ErrorKind::WrongPhase, "not in the action phase"));
        }
        if actor != self.turn {
            return Err(err(ErrorKind::NotYourTurn, "it is not your turn"));
        }
        if matches!(action, PlayerAction::EndActions) {
            return Ok(());
        }
        if self.actions_left == 0 {
            return Err(err(ErrorKind::NoActionsLeft, "no actions left this turn"));
        }
        let loc = self.location(actor);
        let role = self.role(actor);
        match action {
            PlayerAction::Move { target, mv } => self.check_move(actor, *target, mv),
            PlayerAction::BuildStation { remove_from } => {
                if self.has_station(loc) {
                    return Err(RuleError::illegal(
                        "there is already a research station here",
                    ));
                }
                if role != Role::OperationsExpert && !self.has_city_card(actor, loc) {
                    return Err(err(ErrorKind::MissingCard, "you need this city's card"));
                }
                self.check_station_removal(*remove_from)
            }
            PlayerAction::Treat { color } => {
                if self.cubes_at(loc, *color) == 0 {
                    Err(RuleError::illegal("there is no such disease here"))
                } else {
                    Ok(())
                }
            }
            PlayerAction::ShareKnowledge {
                giver,
                receiver,
                city,
            } => {
                if *giver >= self.players.len() || *receiver >= self.players.len() {
                    return Err(err(ErrorKind::UnknownPlayer, "no such player"));
                }
                if giver == receiver || (actor != *giver && actor != *receiver) {
                    return Err(err(
                        ErrorKind::IllegalTarget,
                        "you must be the giver or the receiver",
                    ));
                }
                if self.location(*giver) != self.location(*receiver) {
                    return Err(RuleError::illegal("both players must be in the same city"));
                }
                let may_probe = strict || actor == *giver || self.config.hands_are_open();
                if may_probe && !self.has_city_card(*giver, *city) {
                    return Err(err(
                        ErrorKind::MissingCard,
                        "the giver does not hold that card",
                    ));
                }
                if *city != self.location(*giver) && self.role(*giver) != Role::Researcher {
                    return Err(RuleError::illegal(
                        "only the card of the shared city can be exchanged",
                    ));
                }
                Ok(())
            }
            PlayerAction::DiscoverCure { color, cards } => {
                if !self.has_station(loc) {
                    return Err(RuleError::illegal("you need a research station"));
                }
                if self.cure(*color).is_cured() {
                    return Err(RuleError::illegal("that disease is already cured"));
                }
                if cards.len() != self.cards_for_cure(actor) {
                    return Err(RuleError::illegal(format!(
                        "a cure needs {} cards",
                        self.cards_for_cure(actor)
                    )));
                }
                for (i, c) in cards.iter().enumerate() {
                    if cards[..i].contains(c) {
                        return Err(RuleError::illegal("cards must be distinct"));
                    }
                    if c.color() != *color {
                        return Err(RuleError::illegal("all cards must match the disease color"));
                    }
                    if !self.has_city_card(actor, *c) {
                        return Err(err(ErrorKind::MissingCard, "you do not hold that card"));
                    }
                }
                Ok(())
            }
            PlayerAction::TakeEvent { event } => {
                if role != Role::ContingencyPlanner {
                    return Err(RuleError::illegal(
                        "only the Contingency Planner can do this",
                    ));
                }
                if self.players[actor].stored_event.is_some() {
                    return Err(RuleError::illegal("an event card is already stored"));
                }
                if !self.player_discard.contains(&PlayerCard::Event(*event)) {
                    return Err(err(
                        ErrorKind::MissingCard,
                        "that event is not in the discard pile",
                    ));
                }
                Ok(())
            }
            _ => Err(err(ErrorKind::WrongPhase, "not an action-phase move")),
        }
    }

    fn check_station_removal(&self, remove_from: Option<CityId>) -> Result<(), RuleError> {
        if self.station_count() >= MAX_STATIONS {
            match remove_from {
                Some(c) if self.has_station(c) => Ok(()),
                _ => Err(RuleError::illegal(
                    "all stations are placed: choose one to move",
                )),
            }
        } else if remove_from.is_some() {
            Err(RuleError::illegal("no station needs to be moved yet"))
        } else {
            Ok(())
        }
    }

    fn check_move(
        &self,
        actor: PlayerId,
        target: PlayerId,
        mv: &MoveKind,
    ) -> Result<(), RuleError> {
        if target >= self.players.len() {
            return Err(err(ErrorKind::UnknownPlayer, "no such player"));
        }
        let role = self.role(actor);
        if target != actor && role != Role::Dispatcher {
            return Err(err(
                ErrorKind::IllegalTarget,
                "only the Dispatcher moves other players' pawns",
            ));
        }
        let from = self.location(target);
        let to = mv.destination();
        if from == to {
            return Err(RuleError::illegal("the pawn is already there"));
        }
        match mv {
            MoveKind::Drive { .. } => {
                if !from.is_adjacent(to) {
                    return Err(RuleError::illegal("those cities are not connected"));
                }
            }
            MoveKind::Direct { .. } => {
                if !self.has_city_card(actor, to) {
                    return Err(err(
                        ErrorKind::MissingCard,
                        "you need the destination's card",
                    ));
                }
            }
            MoveKind::Charter { .. } => {
                if !self.has_city_card(actor, from) {
                    return Err(err(
                        ErrorKind::MissingCard,
                        "you need the current city's card",
                    ));
                }
            }
            MoveKind::Shuttle { .. } => {
                if !self.has_station(from) || !self.has_station(to) {
                    return Err(RuleError::illegal("both cities need a research station"));
                }
            }
            MoveKind::OpsExpert { discard, .. } => {
                if role != Role::OperationsExpert || target != actor {
                    return Err(RuleError::illegal(
                        "only the Operations Expert moves this way",
                    ));
                }
                if !self.has_station(from) {
                    return Err(RuleError::illegal("you must start in a research station"));
                }
                if self.ops_move_used {
                    return Err(RuleError::illegal("already used this turn"));
                }
                if !self.has_city_card(actor, *discard) {
                    return Err(err(ErrorKind::MissingCard, "you do not hold that card"));
                }
            }
            MoveKind::Join { .. } => {
                if role != Role::Dispatcher {
                    return Err(RuleError::illegal("only the Dispatcher can do this"));
                }
                let someone_there = self
                    .players
                    .iter()
                    .enumerate()
                    .any(|(i, p)| i != target && p.location == to);
                if !someone_there {
                    return Err(RuleError::illegal("no other pawn is in that city"));
                }
            }
        }
        Ok(())
    }

    fn check_event(
        &self,
        actor: PlayerId,
        play: &EventPlay,
        source: EventSource,
    ) -> Result<(), RuleError> {
        let kind = play.kind();
        let holds = match source {
            EventSource::Hand => self.players[actor].hand.contains(&PlayerCard::Event(kind)),
            EventSource::Stored => self.players[actor].stored_event == Some(kind),
        };
        if !holds {
            return Err(err(ErrorKind::MissingCard, "you do not hold that event"));
        }
        if let Some(w) = &self.window
            && w.kind == WindowKind::EpidemicIntensify
            && kind != EventKind::ResilientPopulation
        {
            return Err(err(
                ErrorKind::WrongPhase,
                "only Resilient Population can be played right now",
            ));
        }
        match play {
            EventPlay::Airlift { target, to } => {
                if *target >= self.players.len() {
                    return Err(err(ErrorKind::UnknownPlayer, "no such player"));
                }
                if self.location(*target) == *to {
                    return Err(RuleError::illegal("the pawn is already there"));
                }
                Ok(())
            }
            EventPlay::Forecast | EventPlay::OneQuietNight => {
                if matches!(play, EventPlay::OneQuietNight) && self.skip_infect {
                    return Err(RuleError::illegal("the next infection is already skipped"));
                }
                Ok(())
            }
            EventPlay::GovernmentGrant { to, remove_from } => {
                if self.has_station(*to) {
                    return Err(RuleError::illegal(
                        "there is already a research station there",
                    ));
                }
                self.check_station_removal(*remove_from)
            }
            EventPlay::ResilientPopulation { city } => {
                if self.infection_discard.contains(city) {
                    Ok(())
                } else {
                    Err(RuleError::illegal(
                        "that card is not in the infection discard pile",
                    ))
                }
            }
        }
    }

    /// The player whose consent an action needs, if any.
    pub(crate) fn consent_from(&self, actor: PlayerId, action: &PlayerAction) -> Option<PlayerId> {
        match action {
            PlayerAction::Move { target, .. } if *target != actor => Some(*target),
            PlayerAction::ShareKnowledge {
                giver, receiver, ..
            } => Some(if actor == *giver { *receiver } else { *giver }),
            PlayerAction::PlayEvent {
                play: EventPlay::Airlift { target, .. },
                ..
            } if *target != actor => Some(*target),
            _ => None,
        }
    }
}
