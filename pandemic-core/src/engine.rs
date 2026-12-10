//! State transitions. `execute` assumes `check` already passed.

use crate::action::*;
use crate::state::*;
use crate::types::*;

impl GameState {
    /// Validate and run one action. On `Err` the state is untouched.
    pub fn apply(
        &mut self,
        actor: PlayerId,
        action: &PlayerAction,
    ) -> Result<Vec<GameEvent>, RuleError> {
        self.check(actor, action)?;
        let mut events = Vec::new();
        match action {
            PlayerAction::Undo => self.plan_undo(actor, &mut events),
            PlayerAction::Reset => self.plan_reset(actor, &mut events),
            PlayerAction::EndActions if self.victory_pending() => {
                self.plan = Default::default();
                self.outcome = Some(Outcome::Won);
                events.push(GameEvent::Won);
            }
            _ => {
                self.plan_record(actor, action);
                self.execute(actor, action, &mut events);
            }
        }
        Ok(events)
    }

    /// Like [`apply`](Self::apply) but without undo bookkeeping, for bot
    /// simulations on throwaway copies. `Undo` and `Reset` are not supported.
    pub(crate) fn apply_unplanned(
        &mut self,
        actor: PlayerId,
        action: &PlayerAction,
    ) -> Result<(), RuleError> {
        if matches!(action, PlayerAction::Undo | PlayerAction::Reset) {
            return Err(RuleError::illegal("simulations cannot undo"));
        }
        self.check(actor, action)?;
        if matches!(action, PlayerAction::EndActions) && self.victory_pending() {
            self.outcome = Some(Outcome::Won);
            return Ok(());
        }
        let mut events = Vec::new();
        self.execute(actor, action, &mut events);
        Ok(())
    }

    /// Run an already-validated action and then advance the turn machine until
    /// the game needs somebody's input again.
    pub(crate) fn execute(
        &mut self,
        actor: PlayerId,
        action: &PlayerAction,
        events: &mut Vec<GameEvent>,
    ) {
        match action {
            PlayerAction::Approve => {
                if let Some(req) = self.pending.take() {
                    events.push(GameEvent::RequestApproved);
                    self.run_action(req.requester, &req.action, events);
                }
            }
            PlayerAction::Decline => {
                self.pending = None;
                events.push(GameEvent::RequestDeclined);
            }
            PlayerAction::CancelRequest => {
                self.pending = None;
                events.push(GameEvent::RequestCancelled);
            }
            other => {
                if let Some(responder) = self.consent_from(actor, other) {
                    self.pending = Some(PendingRequest {
                        requester: actor,
                        responder,
                        action: other.clone(),
                    });
                    events.push(GameEvent::RequestMade {
                        requester: actor,
                        responder,
                    });
                } else {
                    self.run_action(actor, other, events);
                }
            }
        }
        self.advance(events);
    }

    fn run_action(&mut self, actor: PlayerId, action: &PlayerAction, events: &mut Vec<GameEvent>) {
        match action {
            PlayerAction::Move { target, mv } => self.do_move(actor, *target, mv, events),
            PlayerAction::BuildStation { remove_from } => {
                let loc = self.location(actor);
                if self.role(actor) != Role::OperationsExpert {
                    self.discard_city_card(actor, loc, events);
                }
                if let Some(c) = remove_from {
                    self.cities[c.index()].station = false;
                }
                self.cities[loc.index()].station = true;
                self.actions_left -= 1;
                events.push(GameEvent::StationBuilt {
                    city: loc,
                    removed_from: *remove_from,
                });
            }
            PlayerAction::Treat { color } => {
                let loc = self.location(actor);
                let have = self.cubes_at(loc, *color);
                let all = self.cure(*color).is_cured() || self.role(actor) == Role::Medic;
                let removed = if all { have } else { 1 };
                self.cities[loc.index()].cubes[color.index()] -= removed;
                self.supply[color.index()] += removed;
                self.actions_left -= 1;
                events.push(GameEvent::Treated {
                    player: actor,
                    city: loc,
                    color: *color,
                    removed,
                });
                self.check_eradication(events);
            }
            PlayerAction::ShareKnowledge {
                giver,
                receiver,
                city,
            } => {
                let card = PlayerCard::City(*city);
                let hand = &mut self.players[*giver].hand;
                if let Some(pos) = hand.iter().position(|c| *c == card) {
                    hand.remove(pos);
                }
                self.players[*receiver].hand.push(card);
                self.actions_left -= 1;
                events.push(GameEvent::KnowledgeShared {
                    giver: *giver,
                    receiver: *receiver,
                    city: *city,
                });
                if self.players[*receiver].hand.len() > HAND_LIMIT {
                    self.forced_discard = Some(*receiver);
                }
            }
            PlayerAction::DiscoverCure { color, cards } => {
                for c in cards {
                    let hand = &mut self.players[actor].hand;
                    if let Some(pos) = hand.iter().position(|x| *x == PlayerCard::City(*c)) {
                        let card = hand.remove(pos);
                        self.player_discard.push(card);
                    }
                }
                self.cures[color.index()] = CureStatus::Cured;
                self.actions_left -= 1;
                events.push(GameEvent::CureDiscovered {
                    player: actor,
                    color: *color,
                    cards: cards.clone(),
                });
                self.medic_sweep(events);
            }
            PlayerAction::TakeEvent { event } => {
                let card = PlayerCard::Event(*event);
                if let Some(pos) = self.player_discard.iter().position(|c| *c == card) {
                    self.player_discard.remove(pos);
                }
                self.players[actor].stored_event = Some(*event);
                self.actions_left -= 1;
                events.push(GameEvent::EventStored {
                    player: actor,
                    event: *event,
                });
            }
            PlayerAction::EndActions => self.start_draw(),
            PlayerAction::PlayEvent { play, source } => {
                self.play_event(actor, play, *source, events)
            }
            PlayerAction::Discard { card } => {
                let hand = &mut self.players[actor].hand;
                if let Some(pos) = hand.iter().position(|c| c == card) {
                    hand.remove(pos);
                }
                self.player_discard.push(*card);
                events.push(GameEvent::Discarded {
                    player: actor,
                    card: *card,
                });
            }
            PlayerAction::PassWindow => {
                if let Some(w) = &mut self.window {
                    w.awaiting.retain(|p| *p != actor);
                }
            }
            PlayerAction::Undo | PlayerAction::Reset => {}
            PlayerAction::ForecastOrder { order } => {
                if let Some(f) = self.forecast.take() {
                    for (i, c) in order.iter().enumerate() {
                        self.infection_deck.insert(i, *c);
                    }
                    events.push(GameEvent::ForecastDone { player: f.player });
                }
            }
            PlayerAction::Approve | PlayerAction::Decline | PlayerAction::CancelRequest => {}
        }
    }

    fn do_move(
        &mut self,
        actor: PlayerId,
        target: PlayerId,
        mv: &MoveKind,
        events: &mut Vec<GameEvent>,
    ) {
        let from = self.location(target);
        match mv {
            MoveKind::Direct { to } => self.discard_city_card(actor, *to, events),
            MoveKind::Charter { .. } => self.discard_city_card(actor, from, events),
            MoveKind::OpsExpert { discard, .. } => {
                self.discard_city_card(actor, *discard, events);
                self.ops_move_used = true;
            }
            _ => {}
        }
        let to = mv.destination();
        self.players[target].location = to;
        self.actions_left -= 1;
        events.push(GameEvent::Moved {
            player: target,
            by: actor,
            from,
            to,
        });
        self.medic_sweep(events);
    }

    fn discard_city_card(&mut self, player: PlayerId, city: CityId, events: &mut Vec<GameEvent>) {
        let card = PlayerCard::City(city);
        let hand = &mut self.players[player].hand;
        if let Some(pos) = hand.iter().position(|c| *c == card) {
            hand.remove(pos);
            self.player_discard.push(card);
            events.push(GameEvent::Discarded { player, card });
        }
    }

    fn play_event(
        &mut self,
        actor: PlayerId,
        play: &EventPlay,
        source: EventSource,
        events: &mut Vec<GameEvent>,
    ) {
        let kind = play.kind();
        match source {
            EventSource::Hand => {
                let hand = &mut self.players[actor].hand;
                if let Some(pos) = hand.iter().position(|c| *c == PlayerCard::Event(kind)) {
                    hand.remove(pos);
                }
                self.player_discard.push(PlayerCard::Event(kind));
            }
            EventSource::Stored => {
                self.players[actor].stored_event = None;
                self.events_removed.push(kind);
            }
        }
        events.push(GameEvent::EventPlayed {
            player: actor,
            event: kind,
        });
        match play {
            EventPlay::Airlift { target, to } => {
                let from = self.location(*target);
                self.players[*target].location = *to;
                events.push(GameEvent::Moved {
                    player: *target,
                    by: actor,
                    from,
                    to: *to,
                });
                self.medic_sweep(events);
            }
            EventPlay::Forecast => {
                let n = FORECAST_CARDS.min(self.infection_deck.len());
                let cards: Vec<CityId> = self.infection_deck.drain(..n).collect();
                self.forecast = Some(ForecastState {
                    player: actor,
                    cards,
                });
                events.push(GameEvent::ForecastStarted { player: actor });
            }
            EventPlay::GovernmentGrant { to, remove_from } => {
                if let Some(c) = remove_from {
                    self.cities[c.index()].station = false;
                }
                self.cities[to.index()].station = true;
                events.push(GameEvent::StationBuilt {
                    city: *to,
                    removed_from: *remove_from,
                });
            }
            EventPlay::OneQuietNight => self.skip_infect = true,
            EventPlay::ResilientPopulation { city } => {
                if let Some(pos) = self.infection_discard.iter().position(|c| c == city) {
                    self.infection_discard.remove(pos);
                    self.infection_removed.push(*city);
                }
            }
        }
    }

    // ----- Turn machine -------------------------------------------------

    /// Move through the automatic parts of the turn until input is needed.
    pub(crate) fn advance(&mut self, events: &mut Vec<GameEvent>) {
        loop {
            self.prune_waiting();
            if self.outcome.is_some()
                || self.forecast.is_some()
                || self.pending.is_some()
                || self.forced_discard.is_some()
                || self.window.is_some()
            {
                return;
            }
            match self.step {
                Step::Actions => return,
                Step::Draw => self.draw_card(events),
                Step::EpidemicInfect => {
                    self.epidemic_increase_and_infect(events);
                    self.step = Step::EpidemicWindow;
                }
                Step::EpidemicWindow => {
                    self.open_window(WindowKind::EpidemicIntensify);
                    self.step = Step::EpidemicIntensify;
                }
                Step::EpidemicIntensify => {
                    self.intensify(events);
                    self.step = if self.draws_left > 0 {
                        Step::Draw
                    } else {
                        Step::HandLimit
                    };
                }
                Step::HandLimit => {
                    if self.players[self.turn].hand.len() > HAND_LIMIT {
                        self.forced_discard = Some(self.turn);
                    } else {
                        self.step = Step::BeforeInfect;
                    }
                }
                Step::BeforeInfect => {
                    self.open_window(WindowKind::BeforeInfect);
                    self.step = Step::Infect;
                }
                Step::Infect => {
                    if self.skip_infect {
                        self.skip_infect = false;
                        events.push(GameEvent::Skipped {
                            what: "infection".to_string(),
                        });
                    } else {
                        self.infect_cities(events);
                    }
                    self.step = Step::EndTurn;
                }
                Step::EndTurn => {
                    self.turn = (self.turn + 1) % self.players.len();
                    self.turn_number += 1;
                    self.actions_left = ACTIONS_PER_TURN;
                    self.ops_move_used = false;
                    self.step = Step::Actions;
                    events.push(GameEvent::TurnStarted { player: self.turn });
                }
            }
        }
    }

    /// Drop satisfied discards and event windows nobody can use any more.
    fn prune_waiting(&mut self) {
        if let Some(p) = self.forced_discard
            && self.players[p].hand.len() <= HAND_LIMIT
        {
            self.forced_discard = None;
        }
        if let Some(w) = &self.window {
            let kind = w.kind;
            let still: Vec<PlayerId> = w
                .awaiting
                .iter()
                .copied()
                .filter(|p| match kind {
                    WindowKind::BeforeInfect => self.holds_any_event(*p),
                    WindowKind::EpidemicIntensify => {
                        self.holds_event(*p, EventKind::ResilientPopulation)
                    }
                })
                .collect();
            self.window = if still.is_empty() {
                None
            } else {
                Some(Window {
                    kind,
                    awaiting: still,
                })
            };
        }
    }

    fn open_window(&mut self, kind: WindowKind) {
        let awaiting: Vec<PlayerId> = (0..self.players.len())
            .filter(|p| match kind {
                WindowKind::BeforeInfect => self.holds_any_event(*p),
                WindowKind::EpidemicIntensify => {
                    self.holds_event(*p, EventKind::ResilientPopulation)
                }
            })
            .collect();
        if !awaiting.is_empty() {
            self.window = Some(Window { kind, awaiting });
        }
    }

    fn start_draw(&mut self) {
        self.draws_left = CARDS_PER_DRAW;
        self.step = Step::Draw;
    }

    fn draw_card(&mut self, events: &mut Vec<GameEvent>) {
        if self.draws_left == CARDS_PER_DRAW && self.player_deck.len() < CARDS_PER_DRAW as usize {
            self.lose(LossReason::PlayerDeckExhausted, events);
            return;
        }
        let player = self.turn;
        let card = self.player_deck.remove(0);
        self.draws_left -= 1;
        match card {
            PlayerCard::Epidemic => {
                self.epidemics_drawn += 1;
                events.push(GameEvent::EpidemicDrawn { player });
                self.step = Step::EpidemicInfect;
            }
            other => {
                self.players[player].hand.push(other);
                events.push(GameEvent::CardDrawn {
                    player,
                    card: other,
                });
                self.step = if self.draws_left > 0 {
                    Step::Draw
                } else {
                    Step::HandLimit
                };
            }
        }
    }

    fn epidemic_increase_and_infect(&mut self, events: &mut Vec<GameEvent>) {
        let last = (INFECTION_RATES.len() - 1) as u8;
        self.infection_rate_index = (self.infection_rate_index + 1).min(last);
        events.push(GameEvent::EpidemicIncrease {
            infection_rate: self.infection_rate(),
        });

        let Some(city) = self.draw_infection_card(true) else {
            return;
        };
        let color = city.color();
        events.push(GameEvent::EpidemicInfect { city });
        if let Some(by) = self.blocked_by(city, color) {
            events.push(GameEvent::Prevented { city, color, by });
            return;
        }
        let have = self.cubes_at(city, color);
        // Fill up to three cubes; if the city already had some, one more cube triggers
        // a single outbreak.
        let placements = if have == 0 { 3 } else { 3 - have + 1 };
        let mut chain = Vec::new();
        for _ in 0..placements {
            self.place_cube(city, color, &mut chain, events);
            if self.outcome.is_some() {
                return;
            }
        }
    }

    fn intensify(&mut self, events: &mut Vec<GameEvent>) {
        let mut discard = std::mem::take(&mut self.infection_discard);
        self.rng.shuffle(&mut discard);
        discard.extend(std::mem::take(&mut self.infection_deck));
        self.infection_deck = discard;
        events.push(GameEvent::EpidemicIntensify);
    }

    fn infect_cities(&mut self, events: &mut Vec<GameEvent>) {
        for _ in 0..self.infection_rate() {
            let Some(city) = self.draw_infection_card(false) else {
                return;
            };
            events.push(GameEvent::InfectionCardDrawn { city });
            let mut chain = Vec::new();
            self.place_cube(city, city.color(), &mut chain, events);
            if self.outcome.is_some() {
                return;
            }
        }
    }

    /// Draw from the top (or the bottom for an epidemic) and discard. An empty
    /// deck should be unreachable in a real game, so the discard pile is recycled
    /// rather than panicking.
    fn draw_infection_card(&mut self, from_bottom: bool) -> Option<CityId> {
        if self.infection_deck.is_empty() {
            let mut discard = std::mem::take(&mut self.infection_discard);
            self.rng.shuffle(&mut discard);
            self.infection_deck = discard;
        }
        if self.infection_deck.is_empty() {
            return None;
        }
        let city = if from_bottom {
            self.infection_deck.pop()?
        } else {
            self.infection_deck.remove(0)
        };
        self.infection_discard.push(city);
        Some(city)
    }

    // ----- Cubes, outbreaks, cures ------------------------------------

    pub(crate) fn lose(&mut self, reason: LossReason, events: &mut Vec<GameEvent>) {
        if self.outcome.is_none() {
            self.outcome = Some(Outcome::Lost { reason });
            events.push(GameEvent::Lost { reason });
        }
    }

    fn blocked_by(&self, city: CityId, color: Color) -> Option<PreventedBy> {
        if self.cure(color) == CureStatus::Eradicated {
            Some(PreventedBy::Eradicated)
        } else if self.is_quarantined(city) {
            Some(PreventedBy::Quarantine)
        } else if self.cure(color).is_cured() && self.medic_in(city) {
            Some(PreventedBy::Medic)
        } else {
            None
        }
    }

    /// Place one cube, or cause an outbreak when the city is full. `chain` holds the
    /// cities that already broke out during this infection.
    fn place_cube(
        &mut self,
        city: CityId,
        color: Color,
        chain: &mut Vec<CityId>,
        events: &mut Vec<GameEvent>,
    ) {
        if self.outcome.is_some() {
            return;
        }
        if let Some(by) = self.blocked_by(city, color) {
            events.push(GameEvent::Prevented { city, color, by });
            return;
        }
        if self.cubes_at(city, color) >= MAX_CUBES_PER_CITY {
            self.outbreak(city, color, chain, events);
            return;
        }
        if self.supply[color.index()] == 0 {
            self.lose(LossReason::CubesExhausted { color }, events);
            return;
        }
        self.supply[color.index()] -= 1;
        self.cities[city.index()].cubes[color.index()] += 1;
        events.push(GameEvent::CubePlaced { city, color });
    }

    fn outbreak(
        &mut self,
        city: CityId,
        color: Color,
        chain: &mut Vec<CityId>,
        events: &mut Vec<GameEvent>,
    ) {
        if chain.contains(&city) {
            return;
        }
        chain.push(city);
        self.outbreaks += 1;
        events.push(GameEvent::Outbreak { city, color });
        if self.outbreaks >= MAX_OUTBREAKS {
            self.lose(LossReason::OutbreaksReached8, events);
            return;
        }
        for &neighbor in city.neighbors() {
            self.place_cube(neighbor, color, chain, events);
            if self.outcome.is_some() {
                return;
            }
        }
    }

    /// The Medic clears cured diseases from his city for free.
    fn medic_sweep(&mut self, events: &mut Vec<GameEvent>) {
        for player in 0..self.players.len() {
            if self.players[player].role != Role::Medic {
                continue;
            }
            let city = self.players[player].location;
            for color in Color::ALL {
                if !self.cure(color).is_cured() {
                    continue;
                }
                let removed = self.cubes_at(city, color);
                if removed > 0 {
                    self.cities[city.index()].cubes[color.index()] = 0;
                    self.supply[color.index()] += removed;
                    events.push(GameEvent::Treated {
                        player,
                        city,
                        color,
                        removed,
                    });
                }
            }
        }
        self.check_eradication(events);
    }

    fn check_eradication(&mut self, events: &mut Vec<GameEvent>) {
        for color in Color::ALL {
            if self.cure(color) == CureStatus::Cured
                && self.supply[color.index()] == CUBES_PER_COLOR
            {
                self.cures[color.index()] = CureStatus::Eradicated;
                events.push(GameEvent::Eradicated { color });
            }
        }
    }
}
