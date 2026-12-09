mod common;

use common::{blank, check_board_invariants, city_cards, give, must_apply, must_reject, new_game};
use pandemic_core::data::city as c;
use pandemic_core::{
    BarrierKind, CityId, Color, CureStatus, Difficulty, ErrorKind, EventKind, EventPlay,
    EventSource, Game, GameEvent, GameHistory, GameState, MoveKind, NextUndo, Outcome, PlanBarrier,
    PlayerAction, PlayerCard, ReplayError, Role, Step,
};

fn drive(to: CityId) -> PlayerAction {
    PlayerAction::Move {
        target: 0,
        mv: MoveKind::Drive { to },
    }
}

fn play(play: EventPlay) -> PlayerAction {
    PlayerAction::PlayEvent {
        play,
        source: EventSource::Hand,
    }
}

fn event(kind: EventKind) -> PlayerCard {
    PlayerCard::Event(kind)
}

fn cards(ids: &[CityId]) -> Vec<PlayerCard> {
    ids.iter().map(|c| PlayerCard::City(*c)).collect()
}

/// Apply every step (answering consent requests with the named seat), then undo
/// them all one by one and require the exact state from before each step.
/// Returns the state after the last step.
fn roundtrip(s: &mut GameState, steps: Vec<(usize, PlayerAction, Option<usize>)>) -> GameState {
    let mut saved = Vec::new();
    for (actor, action, approver) in &steps {
        saved.push(s.clone());
        must_apply(s, *actor, action.clone());
        if let Some(responder) = approver {
            must_apply(s, *responder, PlayerAction::Approve);
        }
        check_board_invariants(s);
    }
    assert_eq!(s.plan().len(), steps.len());
    let end = s.clone();
    for before in saved.iter().rev() {
        let by = s.turn;
        must_apply(s, by, PlayerAction::Undo);
        assert_eq!(s, before, "undo must restore the exact earlier state");
        assert!(s.pending.is_none(), "a restored state never has a request");
        check_board_invariants(s);
    }
    end
}

// ----- Commit ----------------------------------------------------------------

#[test]
fn the_fourth_action_does_not_commit_and_can_be_undone() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    let deck = s.player_deck.clone();
    let mut last = Vec::new();
    for to in [c::CHICAGO, c::MONTREAL, c::CHICAGO, c::ATLANTA] {
        last = must_apply(&mut s, 0, drive(to));
    }
    assert_eq!(last.len(), 1, "only the move itself happens: {last:?}");
    assert_eq!(s.step, Step::Actions);
    assert_eq!(s.actions_left, 0);
    assert_eq!(s.player_deck, deck, "nothing was drawn");
    assert!(s.check(0, &PlayerAction::EndActions).is_ok());
    assert!(s.view(Some(0)).legal.contains(&PlayerAction::EndActions));

    must_apply(&mut s, 0, PlayerAction::Undo);
    assert_eq!(s.actions_left, 1);
    assert_eq!(s.location(0), c::CHICAGO);
    assert_eq!(s.player_deck, deck);

    must_apply(&mut s, 0, drive(c::ATLANTA));
    let events = must_apply(&mut s, 0, PlayerAction::EndActions);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, GameEvent::CardDrawn { .. }))
    );
    assert_eq!(s.turn, 1);
    assert!(s.plan().is_empty());
    assert!(!s.plan().has_staged());
}

#[test]
fn reset_restores_the_start_of_the_turn_exactly() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 0, &city_cards(&["Chicago"]));
    s.cities[c::CHICAGO.index()].cubes[Color::Blue.index()] = 2;
    s.supply[Color::Blue.index()] -= 2;
    let start = s.clone();

    must_apply(&mut s, 0, drive(c::CHICAGO));
    must_apply(&mut s, 0, PlayerAction::Treat { color: Color::Blue });
    must_apply(&mut s, 0, PlayerAction::BuildStation { remove_from: None });
    assert_eq!(s.plan().len(), 3);
    assert_eq!(
        must_reject(&mut s, 1, PlayerAction::Reset).kind,
        ErrorKind::NotYourTurn
    );

    let events = must_apply(&mut s, 0, PlayerAction::Reset);
    assert_eq!(
        events,
        vec![GameEvent::PlanReset {
            by: 0,
            steps: 3,
            barrier: None
        }]
    );
    assert_eq!(s, start);
    assert_eq!(
        must_reject(&mut s, 0, PlayerAction::Reset).kind,
        ErrorKind::IllegalAction
    );
    assert_eq!(
        must_reject(&mut s, 0, PlayerAction::Undo).kind,
        ErrorKind::IllegalAction
    );
}

#[test]
fn undo_and_reset_do_not_consume_randomness_or_log_hidden_state() {
    let mut game = new_game(3, Difficulty::Standard, 21);
    let who = game.state().turn;
    let legal = game.state().legal_actions(who);
    let mv = legal
        .iter()
        .find(|a| matches!(a, PlayerAction::Move { .. }))
        .expect("some move")
        .clone();
    let start = game.state().clone();
    let rev = game.revision();
    game.apply(who, mv).unwrap();
    game.apply(who, PlayerAction::Undo).unwrap();
    assert_eq!(game.state(), &start);
    assert_eq!(game.revision(), rev + 2, "undo is an accepted action");
}

#[test]
fn the_next_turn_starts_with_an_empty_plan() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    must_apply(&mut s, 0, drive(c::CHICAGO));
    must_apply(&mut s, 0, PlayerAction::EndActions);
    assert_eq!(s.turn, 1);
    assert!(s.plan().is_empty());
    let view = s.view(Some(1));
    assert_eq!(view.plan.undoable, 0);
    assert_eq!(view.plan.next_undo, None);
    assert!(!view.legal.contains(&PlayerAction::Undo));
    assert_eq!(
        must_reject(&mut s, 0, PlayerAction::Undo).kind,
        ErrorKind::NotYourTurn
    );
    assert_eq!(
        must_reject(&mut s, 1, PlayerAction::Undo).kind,
        ErrorKind::IllegalAction
    );
}

#[test]
fn after_the_commit_nothing_can_be_taken_back() {
    // Event window before infecting.
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 1, &[event(EventKind::OneQuietNight)]);
    must_apply(&mut s, 0, drive(c::CHICAGO));
    must_apply(&mut s, 0, PlayerAction::EndActions);
    assert!(s.window.is_some());
    assert!(s.plan().is_empty());
    for who in 0..2 {
        for a in [PlayerAction::Undo, PlayerAction::Reset] {
            assert_eq!(must_reject(&mut s, who, a).kind, ErrorKind::WrongPhase);
        }
    }
    assert!(!s.view(Some(0)).legal.contains(&PlayerAction::Undo));
    must_apply(&mut s, 1, PlayerAction::PassWindow);
    assert_eq!(s.turn, 1);
    assert!(s.plan().is_empty());

    // Hand-limit discard after the draw.
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(
        &mut s,
        0,
        &cards(&[
            c::ALGIERS,
            c::BANGKOK,
            c::BEIJING,
            c::BOGOTA,
            c::CAIRO,
            c::HONG_KONG,
            c::MANILA,
        ]),
    );
    must_apply(&mut s, 0, PlayerAction::EndActions);
    assert_eq!(s.forced_discard, Some(0));
    assert_eq!(s.step, Step::HandLimit);
    for a in [PlayerAction::Undo, PlayerAction::Reset] {
        assert_eq!(must_reject(&mut s, 0, a).kind, ErrorKind::WrongPhase);
    }
}

// ----- Teammate events ---------------------------------------------------------

#[test]
fn teammate_events_without_new_information_are_ordinary_undoable_steps() {
    let mut s = blank(&[Role::Researcher, Role::Scientist, Role::Medic]);
    give(
        &mut s,
        1,
        &[
            event(EventKind::Airlift),
            event(EventKind::GovernmentGrant),
            event(EventKind::OneQuietNight),
            event(EventKind::ResilientPopulation),
        ],
    );
    s.infection_deck.retain(|x| *x != c::PARIS);
    s.infection_discard = vec![c::PARIS];

    let mut saved = vec![s.clone()];
    must_apply(&mut s, 0, drive(c::CHICAGO));
    for p in [
        play(EventPlay::Airlift {
            target: 1,
            to: c::SYDNEY,
        }),
        play(EventPlay::GovernmentGrant {
            to: c::MIAMI,
            remove_from: None,
        }),
        play(EventPlay::OneQuietNight),
        play(EventPlay::ResilientPopulation { city: c::PARIS }),
    ] {
        saved.push(s.clone());
        must_apply(&mut s, 1, p);
    }
    assert_eq!(s.plan().len(), 5);
    assert_eq!(s.plan().barrier(), None);
    let view = s.view(Some(2));
    assert_eq!(view.plan.undoable, 5);
    assert_eq!(view.plan.barrier, None);
    assert!(matches!(
        view.plan.next_undo,
        Some(NextUndo { actor: 1, .. })
    ));

    // Only the active player and the author of the newest step may undo.
    assert!(!view.legal.contains(&PlayerAction::Undo));
    let v1 = s.view(Some(1));
    assert!(v1.legal.contains(&PlayerAction::Undo));
    assert!(!v1.legal.contains(&PlayerAction::Reset));
    let v0 = s.view(Some(0));
    assert!(v0.legal.contains(&PlayerAction::Undo) && v0.legal.contains(&PlayerAction::Reset));
    for a in [PlayerAction::Undo, PlayerAction::Reset] {
        assert_eq!(must_reject(&mut s, 2, a).kind, ErrorKind::NotYourTurn);
    }
    assert_eq!(
        must_reject(&mut s, 1, PlayerAction::Reset).kind,
        ErrorKind::NotYourTurn
    );

    for i in (1..=4).rev() {
        must_apply(&mut s, 1, PlayerAction::Undo);
        assert_eq!(s, saved[i]);
    }
    // The newest step is now the active player's own.
    assert_eq!(
        must_reject(&mut s, 1, PlayerAction::Undo).kind,
        ErrorKind::NotYourTurn
    );
    // The active player may take back a teammate's newest event too.
    must_apply(&mut s, 1, play(EventPlay::OneQuietNight));
    must_apply(&mut s, 0, PlayerAction::Undo);
    assert_eq!(s, saved[1]);
    must_apply(&mut s, 0, PlayerAction::Undo);
    assert_eq!(s, saved[0]);
}

// ----- Forecast barrier --------------------------------------------------------

#[test]
fn forecast_is_a_barrier_that_locks_earlier_steps() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 1, &[event(EventKind::Forecast)]);
    let original: Vec<CityId> = s.infection_deck[..6].to_vec();

    must_apply(&mut s, 0, drive(c::CHICAGO));
    must_apply(&mut s, 0, drive(c::MONTREAL));
    must_apply(&mut s, 1, play(EventPlay::Forecast));
    assert_eq!(s.plan().len(), 0);
    let barrier = PlanBarrier {
        actor: 1,
        kind: BarrierKind::Forecast,
    };
    assert_eq!(s.plan().barrier(), Some(barrier));
    assert_eq!(s.view(Some(0)).plan.barrier, Some(barrier));

    // Only the player who played it sees the revealed cards.
    assert_eq!(s.view(Some(1)).forecast.as_deref(), Some(&original[..]));
    assert_eq!(s.view(Some(0)).forecast, None);
    assert_eq!(s.view(None).forecast, None);

    for who in 0..2 {
        for a in [PlayerAction::Undo, PlayerAction::Reset] {
            assert_eq!(must_reject(&mut s, who, a).kind, ErrorKind::WrongPhase);
        }
    }

    let mut order = original.clone();
    order.reverse();
    let events = must_apply(
        &mut s,
        1,
        PlayerAction::ForecastOrder {
            order: order.clone(),
        },
    );
    assert!(matches!(
        events[..],
        [GameEvent::ForecastDone { player: 1 }]
    ));
    assert_eq!(s.plan().len(), 0, "the order is never a step");
    assert_eq!(s.infection_deck[..6], order[..]);
    let after = s.clone();
    for a in [PlayerAction::Undo, PlayerAction::Reset] {
        assert_eq!(must_reject(&mut s, 0, a).kind, ErrorKind::IllegalAction);
    }

    must_apply(&mut s, 0, drive(c::CHICAGO));
    must_apply(&mut s, 0, PlayerAction::Undo);
    assert_eq!(s, after);
    must_apply(&mut s, 0, drive(c::CHICAGO));
    must_apply(&mut s, 0, drive(c::ATLANTA));
    let events = must_apply(&mut s, 0, PlayerAction::Reset);
    assert_eq!(
        events,
        vec![GameEvent::PlanReset {
            by: 0,
            steps: 2,
            barrier: Some(barrier)
        }]
    );
    assert_eq!(s, after);
    assert_eq!(s.location(0), c::MONTREAL, "earlier steps stay locked");
    assert_ne!(s.infection_deck[..6], original[..]);
    assert!(!s.players[1].hand.contains(&event(EventKind::Forecast)));
    assert!(s.player_discard.contains(&event(EventKind::Forecast)));
}

#[test]
fn a_stored_forecast_is_a_barrier_too() {
    let mut s = blank(&[Role::ContingencyPlanner, Role::Scientist]);
    s.players[0].stored_event = Some(EventKind::Forecast);
    must_apply(&mut s, 0, drive(c::CHICAGO));
    must_apply(
        &mut s,
        0,
        PlayerAction::PlayEvent {
            play: EventPlay::Forecast,
            source: EventSource::Stored,
        },
    );
    assert_eq!(s.plan().len(), 0);
    assert!(s.plan().barrier().is_some());

    // The stored copy leaves the game for good: a later Reset cannot bring it back.
    let mut order = s.view(Some(0)).forecast.expect("revealed to its player");
    order.reverse();
    must_apply(&mut s, 0, PlayerAction::ForecastOrder { order });
    must_apply(&mut s, 0, drive(c::ATLANTA));
    must_apply(&mut s, 0, PlayerAction::Reset);
    assert_eq!(
        s.location(0),
        c::CHICAGO,
        "the step before the Forecast stays locked"
    );
    assert_eq!(s.players[0].stored_event, None);
    assert!(s.events_removed.contains(&EventKind::Forecast));
    assert!(!s.player_discard.contains(&event(EventKind::Forecast)));
}

// ----- Compound restoration -----------------------------------------------------

#[test]
fn share_knowledge_consent_flow_is_one_undo_step() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 0, &city_cards(&["Chicago"]));
    let start = s.clone();
    let ask = PlayerAction::ShareKnowledge {
        giver: 0,
        receiver: 1,
        city: c::CHICAGO,
    };

    must_apply(&mut s, 0, ask.clone());
    assert!(s.pending.is_some());
    assert!(s.plan().has_staged());
    assert_eq!(s.plan().len(), 0);
    for a in [PlayerAction::Undo, PlayerAction::Reset] {
        assert_eq!(must_reject(&mut s, 0, a).kind, ErrorKind::WrongPhase);
    }
    must_apply(&mut s, 1, PlayerAction::Decline);
    assert_eq!(s, start);
    assert!(!s.plan().has_staged());

    must_apply(&mut s, 0, ask.clone());
    must_apply(&mut s, 0, PlayerAction::CancelRequest);
    assert_eq!(s, start);

    must_apply(&mut s, 0, ask.clone());
    must_apply(&mut s, 1, PlayerAction::Approve);
    assert_eq!(s.plan().len(), 1);
    assert!(!s.plan().has_staged());
    assert_eq!(
        s.view(Some(1)).plan.next_undo,
        Some(NextUndo {
            actor: 0,
            action: ask.clone()
        })
    );
    must_apply(&mut s, 0, PlayerAction::Undo);
    assert_eq!(s, start);
    assert!(s.pending.is_none());
}

#[test]
fn share_knowledge_overflow_discard_can_be_undone_through() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 0, &city_cards(&["Chicago"]));
    give(
        &mut s,
        1,
        &cards(&[
            c::ALGIERS,
            c::BANGKOK,
            c::BEIJING,
            c::BOGOTA,
            c::CAIRO,
            c::HONG_KONG,
            c::MANILA,
        ]),
    );
    let start = s.clone();
    must_apply(
        &mut s,
        0,
        PlayerAction::ShareKnowledge {
            giver: 0,
            receiver: 1,
            city: c::CHICAGO,
        },
    );
    must_apply(&mut s, 1, PlayerAction::Approve);
    assert_eq!(s.forced_discard, Some(1));
    let forced = s.clone();
    // The requester authored the newest step, so the discarding player cannot undo yet.
    assert!(!s.view(Some(1)).legal.contains(&PlayerAction::Undo));
    assert!(s.view(Some(0)).legal.contains(&PlayerAction::Undo));

    must_apply(
        &mut s,
        1,
        PlayerAction::Discard {
            card: PlayerCard::City(c::ALGIERS),
        },
    );
    assert_eq!(s.forced_discard, None);
    assert_eq!(s.plan().len(), 2);
    assert!(s.view(Some(1)).legal.contains(&PlayerAction::Undo));

    must_apply(&mut s, 1, PlayerAction::Undo);
    assert_eq!(s, forced);
    must_apply(&mut s, 0, PlayerAction::Undo);
    assert_eq!(s, start);

    // Reset is also allowed while the discard is still owed.
    must_apply(
        &mut s,
        0,
        PlayerAction::ShareKnowledge {
            giver: 0,
            receiver: 1,
            city: c::CHICAGO,
        },
    );
    must_apply(&mut s, 1, PlayerAction::Approve);
    must_apply(&mut s, 0, PlayerAction::Reset);
    assert_eq!(s, start);
}

#[test]
fn dispatcher_moves_and_airlifts_of_other_pawns_restore_cleanly() {
    let mut s = blank(&[Role::Dispatcher, Role::Researcher]);
    let ask = PlayerAction::Move {
        target: 1,
        mv: MoveKind::Drive { to: c::CHICAGO },
    };
    let start = s.clone();
    must_apply(&mut s, 0, ask.clone());
    must_apply(&mut s, 1, PlayerAction::Decline);
    assert_eq!(s, start);
    let end = roundtrip(&mut s, vec![(0, ask, Some(1))]);
    assert_eq!(end.location(1), c::CHICAGO);

    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 0, &[event(EventKind::Airlift)]);
    let end = roundtrip(
        &mut s,
        vec![(
            0,
            play(EventPlay::Airlift {
                target: 1,
                to: c::SYDNEY,
            }),
            Some(1),
        )],
    );
    assert_eq!(end.location(1), c::SYDNEY);
}

#[test]
fn cure_with_medic_sweep_and_eradication_restores() {
    let mut s = blank(&[Role::Medic, Role::Researcher]);
    s.cities[c::ATLANTA.index()].cubes[Color::Blue.index()] = 2;
    s.supply[Color::Blue.index()] -= 2;
    let blue = [
        c::CHICAGO,
        c::MONTREAL,
        c::NEW_YORK,
        c::WASHINGTON,
        c::SAN_FRANCISCO,
    ];
    give(&mut s, 0, &cards(&blue));
    let end = roundtrip(
        &mut s,
        vec![(
            0,
            PlayerAction::DiscoverCure {
                color: Color::Blue,
                cards: blue.to_vec(),
            },
            None,
        )],
    );
    assert_eq!(end.cure(Color::Blue), CureStatus::Eradicated);
    assert_eq!(s.cure(Color::Blue), CureStatus::Uncured);
}

#[test]
fn treating_the_last_cube_of_a_cured_disease_restores() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    s.players[0].location = c::LIMA;
    s.cities[c::LIMA.index()].cubes[Color::Yellow.index()] = 1;
    s.supply[Color::Yellow.index()] -= 1;
    s.cures[Color::Yellow.index()] = CureStatus::Cured;
    let end = roundtrip(
        &mut s,
        vec![(
            0,
            PlayerAction::Treat {
                color: Color::Yellow,
            },
            None,
        )],
    );
    assert_eq!(end.cure(Color::Yellow), CureStatus::Eradicated);
    assert_eq!(s.cure(Color::Yellow), CureStatus::Cured);
}

#[test]
fn operations_expert_special_move_flag_comes_back() {
    let mut s = blank(&[Role::OperationsExpert, Role::Scientist]);
    give(&mut s, 0, &city_cards(&["Tokyo"]));
    let mv = PlayerAction::Move {
        target: 0,
        mv: MoveKind::OpsExpert {
            to: c::SYDNEY,
            discard: c::TOKYO,
        },
    };
    let end = roundtrip(&mut s, vec![(0, mv.clone(), None)]);
    assert!(end.ops_move_used);
    assert!(!s.ops_move_used);
    must_apply(&mut s, 0, mv);
}

#[test]
fn contingency_planner_take_and_play_stored_event_restore() {
    let mut s = blank(&[Role::ContingencyPlanner, Role::Scientist]);
    s.player_discard.push(event(EventKind::OneQuietNight));
    let end = roundtrip(
        &mut s,
        vec![
            (
                0,
                PlayerAction::TakeEvent {
                    event: EventKind::OneQuietNight,
                },
                None,
            ),
            (
                0,
                PlayerAction::PlayEvent {
                    play: EventPlay::OneQuietNight,
                    source: EventSource::Stored,
                },
                None,
            ),
        ],
    );
    assert!(end.skip_infect);
    assert_eq!(end.events_removed, vec![EventKind::OneQuietNight]);
    assert_eq!(s.players[0].stored_event, None);
    assert!(s.player_discard.contains(&event(EventKind::OneQuietNight)));
}

#[test]
fn station_building_removal_and_grants_restore() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    for city in [c::CHICAGO, c::MIAMI, c::LIMA, c::SYDNEY, c::TOKYO] {
        s.cities[city.index()].station = true;
    }
    assert_eq!(s.station_count(), 6);
    s.players[0].location = c::WASHINGTON;
    give(&mut s, 0, &city_cards(&["Washington"]));
    give(&mut s, 1, &[event(EventKind::GovernmentGrant)]);
    let end = roundtrip(
        &mut s,
        vec![
            (
                0,
                PlayerAction::BuildStation {
                    remove_from: Some(c::TOKYO),
                },
                None,
            ),
            (
                1,
                play(EventPlay::GovernmentGrant {
                    to: c::PARIS,
                    remove_from: Some(c::LIMA),
                }),
                None,
            ),
        ],
    );
    assert!(end.has_station(c::PARIS) && end.has_station(c::WASHINGTON));
    assert!(!end.has_station(c::TOKYO) && !end.has_station(c::LIMA));
    assert_eq!(s.station_count(), 6);
}

// ----- Winning cure ---------------------------------------------------------------

#[test]
fn the_winning_cure_is_pending_until_the_turn_is_committed() {
    let mut s = blank(&[Role::Scientist, Role::Researcher]);
    for color in [Color::Yellow, Color::Black, Color::Red] {
        s.cures[color.index()] = CureStatus::Cured;
    }
    give(
        &mut s,
        0,
        &city_cards(&["Atlanta", "Chicago", "Montréal", "New York"]),
    );
    let start = s.clone();
    let cure = PlayerAction::DiscoverCure {
        color: Color::Blue,
        cards: vec![c::ATLANTA, c::CHICAGO, c::MONTREAL, c::NEW_YORK],
    };

    let events = must_apply(&mut s, 0, cure.clone());
    assert!(!events.contains(&GameEvent::Won));
    assert_eq!(s.outcome, None);
    let view = s.view(Some(0));
    assert!(view.victory_pending);
    assert_eq!(view.outcome, None);
    assert!(view.legal.contains(&PlayerAction::EndActions));

    must_apply(&mut s, 0, drive(c::CHICAGO));
    must_apply(&mut s, 0, PlayerAction::Undo);
    must_apply(&mut s, 0, PlayerAction::Undo);
    assert_eq!(s, start);
    assert!(!s.view(Some(0)).victory_pending);

    must_apply(&mut s, 0, cure);
    let (player_deck, infection_deck) = (s.player_deck.clone(), s.infection_deck.clone());
    let events = must_apply(&mut s, 0, PlayerAction::EndActions);
    assert_eq!(events, vec![GameEvent::Won]);
    assert_eq!(s.outcome, Some(Outcome::Won));
    assert_eq!(s.player_deck, player_deck);
    assert_eq!(s.infection_deck, infection_deck);
    assert!(!s.view(Some(0)).victory_pending);
    for a in [
        PlayerAction::Undo,
        PlayerAction::Reset,
        PlayerAction::EndActions,
    ] {
        assert_eq!(must_reject(&mut s, 0, a).kind, ErrorKind::GameOver);
    }
}

// ----- Private-hand probing (A1) ----------------------------------------------------

fn probe_state(giver_has_card: bool) -> GameState {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    assert!(!s.config.hands_are_open());
    if giver_has_card {
        give(&mut s, 1, &city_cards(&["Atlanta"]));
    }
    s
}

#[test]
fn private_hands_do_not_leak_through_share_knowledge_validation() {
    let ask = PlayerAction::ShareKnowledge {
        giver: 1,
        receiver: 0,
        city: c::ATLANTA,
    };
    let mut with = probe_state(true);
    let mut without = probe_state(false);
    assert_eq!(with.check(0, &ask), without.check(0, &ask));
    assert!(with.check(0, &ask).is_ok());
    assert_eq!(
        with.compact_legal_actions(0),
        without.compact_legal_actions(0)
    );
    assert!(without.compact_legal_actions(0).contains(&ask));

    must_apply(&mut with, 0, ask.clone());
    must_apply(&mut without, 0, ask.clone());

    // The giver's own answer is where ownership matters.
    let legal = without.compact_legal_actions(1);
    assert!(legal.contains(&PlayerAction::Decline));
    assert!(!legal.contains(&PlayerAction::Approve));
    assert_eq!(
        must_reject(&mut without, 1, PlayerAction::Approve).kind,
        ErrorKind::MissingCard
    );
    assert!(
        with.compact_legal_actions(1)
            .contains(&PlayerAction::Approve)
    );
    must_apply(&mut with, 1, PlayerAction::Approve);
    assert!(with.players[0].hand.contains(&PlayerCard::City(c::ATLANTA)));
    must_apply(&mut without, 1, PlayerAction::Decline);
}

#[test]
fn open_hands_keep_the_strict_ownership_check() {
    let ask = PlayerAction::ShareKnowledge {
        giver: 1,
        receiver: 0,
        city: c::ATLANTA,
    };
    let mut s = probe_state(false);
    s.config.open_hands = Some(true);
    assert_eq!(
        must_reject(&mut s, 0, ask.clone()).kind,
        ErrorKind::MissingCard
    );
    assert!(!s.compact_legal_actions(0).contains(&ask));
}

// ----- Replay versioning (A4) and redaction (A5) ----------------------------------------

#[test]
fn old_histories_are_rejected_and_current_ones_replay() {
    let mut game = new_game(2, Difficulty::Standard, 3);
    let who = game.state().turn;
    let mv = game
        .state()
        .legal_actions(who)
        .into_iter()
        .find(|a| matches!(a, PlayerAction::Move { .. }))
        .unwrap();
    game.apply(who, mv).unwrap();
    let history = game.history();
    assert_eq!(history.rules, GameHistory::RULES_REV);
    assert_eq!(Game::replay(&history).unwrap().state(), game.state());

    let mut old = history.clone();
    old.rules = 0;
    let err = Game::replay(&old).unwrap_err();
    assert_eq!(
        err,
        ReplayError::Version {
            found: 0,
            expected: GameHistory::RULES_REV
        }
    );
    assert!(err.to_string().contains("older turn rules"));

    let json = serde_json::to_string(&history).unwrap();
    let stripped = json.replace(&format!("\"rules\":{},", GameHistory::RULES_REV), "");
    assert!(!stripped.contains("\"rules\""));
    let loaded: GameHistory = serde_json::from_str(&stripped).unwrap();
    assert_eq!(loaded.rules, 0);
    assert!(matches!(
        Game::replay(&loaded),
        Err(ReplayError::Version { .. })
    ));
}

#[test]
fn forecast_order_is_redacted_for_everyone_but_its_author() {
    let s = blank(&[Role::Researcher, Role::Scientist, Role::Medic]);
    let order = PlayerAction::ForecastOrder {
        order: vec![c::ATLANTA, c::CHICAGO],
    };
    let hidden = PlayerAction::ForecastOrder { order: vec![] };
    assert_eq!(s.redact_action(Some(1), 1, &order), order);
    assert_eq!(s.redact_action(Some(0), 1, &order), hidden);
    assert_eq!(s.redact_action(Some(2), 1, &order), hidden);
    assert_eq!(s.redact_action(None, 1, &order), hidden);
    let other = drive(c::CHICAGO);
    assert_eq!(s.redact_action(None, 1, &other), other);
}

// ----- Views never carry snapshots --------------------------------------------------------

#[test]
fn views_carry_only_the_plan_summary() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    must_apply(&mut s, 0, drive(c::CHICAGO));
    must_apply(&mut s, 0, drive(c::MONTREAL));
    for viewer in [Some(0), Some(1), None] {
        let json = serde_json::to_string(&s.view(viewer)).unwrap();
        for forbidden in [
            "before",
            "snapshots",
            "staged",
            "\"rng\"",
            "seed",
            "\"infection_deck\"",
            "\"player_deck\"",
        ] {
            assert!(!json.contains(forbidden), "view leaks {forbidden}: {json}");
        }
        assert!(json.contains("\"plan\":{\"undoable\":2"));
        assert!(json.contains("\"victory_pending\":false"));
    }
}
