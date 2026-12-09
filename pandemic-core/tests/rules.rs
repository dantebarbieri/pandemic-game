mod common;

use common::{blank, city_cards, give, infect_next, must_apply, must_reject};
use pandemic_core::data::city as c;
use pandemic_core::{
    CityId, Color, CureStatus, ErrorKind, EventKind, EventPlay, EventSource, Game, GameConfig,
    GameEvent, LossReason, MoveKind, Outcome, PlayerAction, PlayerCard, PreventedBy, Role, Step,
    Waiting, WindowKind,
};
use serde_json::json;

const BLACK: usize = Color::Black as usize;

fn outbreak_count(events: &[GameEvent]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, GameEvent::Outbreak { .. }))
        .count()
}

// ----- Infection, outbreaks, epidemics -------------------------------------

#[test]
fn outbreak_chain_hits_each_city_once() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    let origin = [c::CAIRO, c::ALGIERS, c::ISTANBUL];
    for cid in origin {
        s.cities[cid.index()].cubes[BLACK] = 3;
        s.supply[BLACK] -= 3;
    }
    infect_next(&mut s, &[c::CAIRO, c::SYDNEY]);

    let events = must_apply(&mut s, 0, PlayerAction::EndActions);

    assert_eq!(outbreak_count(&events), 3);
    assert_eq!(s.outbreaks, 3);
    for cid in origin {
        assert_eq!(s.cubes_at(cid, Color::Black), 3, "{}", cid.name());
    }
    for cid in CityId::all().filter(|x| !origin.contains(x)) {
        let expected = origin.iter().filter(|o| o.is_adjacent(cid)).count() as u8;
        assert_eq!(s.cubes_at(cid, Color::Black), expected, "{}", cid.name());
    }
    assert_eq!(s.cubes_at(c::SYDNEY, Color::Red), 1);
    assert_eq!(s.turn, 1);
}

#[test]
fn the_eighth_outbreak_loses() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    s.outbreaks = 7;
    s.cities[c::CAIRO.index()].cubes[BLACK] = 3;
    s.supply[BLACK] -= 3;
    infect_next(&mut s, &[c::CAIRO]);
    must_apply(&mut s, 0, PlayerAction::EndActions);
    assert_eq!(
        s.outcome,
        Some(Outcome::Lost {
            reason: LossReason::OutbreaksReached8
        })
    );
    let err = must_reject(&mut s, 0, PlayerAction::EndActions);
    assert_eq!(err.kind, ErrorKind::GameOver);
}

#[test]
fn running_out_of_cubes_loses() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    s.supply[BLACK] = 0;
    infect_next(&mut s, &[c::ALGIERS]);
    must_apply(&mut s, 0, PlayerAction::EndActions);
    assert_eq!(
        s.outcome,
        Some(Outcome::Lost {
            reason: LossReason::CubesExhausted {
                color: Color::Black
            }
        })
    );
}

#[test]
fn drawing_from_an_exhausted_deck_loses() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    s.player_deck = city_cards(&["Sydney"]);
    must_apply(&mut s, 0, PlayerAction::EndActions);
    assert_eq!(
        s.outcome,
        Some(Outcome::Lost {
            reason: LossReason::PlayerDeckExhausted
        })
    );
}

#[test]
fn an_epidemic_raises_the_rate_infects_the_bottom_card_and_intensifies() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    s.player_deck = vec![
        PlayerCard::Epidemic,
        PlayerCard::City(c::LIMA),
        PlayerCard::City(c::SANTIAGO),
    ];
    s.epidemics_drawn = 0;
    // Paris and London were drawn earlier; the bottom card is Washington.
    s.infection_deck
        .retain(|x| ![c::PARIS, c::LONDON, c::WASHINGTON].contains(x));
    s.infection_deck.push(c::WASHINGTON);
    s.infection_discard = vec![c::PARIS, c::LONDON];
    // Player 1 can play Resilient Population in the window before Intensify.
    give(
        &mut s,
        1,
        &[PlayerCard::Event(EventKind::ResilientPopulation)],
    );

    let events = must_apply(&mut s, 0, PlayerAction::EndActions);
    assert!(events.contains(&GameEvent::EpidemicDrawn { player: 0 }));
    assert_eq!(s.epidemics_drawn, 1);
    assert_eq!(s.infection_rate_index, 1);
    assert_eq!(s.cubes_at(c::WASHINGTON, Color::Blue), 3);
    assert_eq!(
        s.infection_discard,
        vec![c::PARIS, c::LONDON, c::WASHINGTON]
    );
    assert_eq!(s.step, Step::EpidemicIntensify);
    assert_eq!(
        s.waiting_for(),
        Waiting::Window {
            kind: WindowKind::EpidemicIntensify,
            players: vec![1]
        }
    );

    // Other events are not allowed in this window, Resilient Population is.
    let err = must_reject(&mut s, 0, PlayerAction::EndActions);
    assert_eq!(err.kind, ErrorKind::WrongPhase);
    must_apply(
        &mut s,
        1,
        PlayerAction::PlayEvent {
            play: EventPlay::ResilientPopulation {
                city: c::WASHINGTON,
            },
            source: EventSource::Hand,
        },
    );
    assert_eq!(s.infection_removed, vec![c::WASHINGTON]);

    // Intensify shuffled only Paris and London to the top, and the infect step
    // (rate 2) drew exactly those two.
    assert_eq!(s.turn, 1);
    let mut drawn = s.infection_discard.clone();
    drawn.sort();
    let mut expected = vec![c::PARIS, c::LONDON];
    expected.sort();
    assert_eq!(drawn, expected);
    assert_eq!(s.cubes_at(c::PARIS, Color::Blue), 1);
    assert_eq!(s.cubes_at(c::LONDON, Color::Blue), 1);
    assert!(!s.infection_deck.contains(&c::WASHINGTON));
    // The second drawn card still reached the hand after the epidemic resolved.
    assert!(s.players[0].hand.contains(&PlayerCard::City(c::LIMA)));
    assert_eq!(s.infection_deck.len(), 48 - 1 - 2);
}

#[test]
fn an_epidemic_on_a_city_with_cubes_causes_one_outbreak() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    s.player_deck = vec![
        PlayerCard::Epidemic,
        PlayerCard::City(c::LIMA),
        PlayerCard::City(c::SANTIAGO),
    ];
    s.infection_deck.retain(|x| *x != c::ALGIERS);
    s.infection_deck.push(c::ALGIERS);
    s.cities[c::ALGIERS.index()].cubes[BLACK] = 1;
    s.supply[BLACK] -= 1;
    // Without this event the intensified Algiers card would be drawn right away
    // and break out a second time.
    give(
        &mut s,
        1,
        &[PlayerCard::Event(EventKind::ResilientPopulation)],
    );

    let events = must_apply(&mut s, 0, PlayerAction::EndActions);
    assert_eq!(s.cubes_at(c::ALGIERS, Color::Black), 3);
    assert_eq!(outbreak_count(&events), 1);
    assert_eq!(s.outbreaks, 1);
    must_apply(
        &mut s,
        1,
        PlayerAction::PlayEvent {
            play: EventPlay::ResilientPopulation { city: c::ALGIERS },
            source: EventSource::Hand,
        },
    );
    assert_eq!(s.outbreaks, 1);
}

#[test]
fn cards_are_drawn_one_at_a_time() {
    // The second card must not be available during the epidemic's window.
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    s.player_deck = vec![
        PlayerCard::Epidemic,
        PlayerCard::Event(EventKind::ResilientPopulation),
        PlayerCard::City(c::LIMA),
    ];
    give(&mut s, 1, &[PlayerCard::Event(EventKind::OneQuietNight)]);
    // Window is empty for player 0 (the card is still in the deck).
    must_apply(&mut s, 0, PlayerAction::EndActions);
    assert!(s.window.is_none() || s.window.as_ref().unwrap().kind == WindowKind::BeforeInfect);
    assert!(
        s.players[0]
            .hand
            .contains(&PlayerCard::Event(EventKind::ResilientPopulation))
    );
}

// ----- Quarantine Specialist and Medic --------------------------------------

#[test]
fn quarantine_specialist_blocks_her_city_and_its_neighbours() {
    let mut s = blank(&[Role::QuarantineSpecialist, Role::Researcher]);
    // Atlanta and its neighbours are protected; New York is two steps away.
    infect_next(&mut s, &[c::ATLANTA, c::WASHINGTON, c::NEW_YORK]);
    s.infection_rate_index = 3; // three cards per infection step
    let events = must_apply(&mut s, 0, PlayerAction::EndActions);
    for cid in [c::ATLANTA, c::WASHINGTON] {
        assert!(events.contains(&GameEvent::Prevented {
            city: cid,
            color: Color::Blue,
            by: PreventedBy::Quarantine
        }));
        assert_eq!(s.cubes_at(cid, Color::Blue), 0);
    }
    assert_eq!(s.cubes_at(c::NEW_YORK, Color::Blue), 1);
}

#[test]
fn quarantine_stops_outbreaks_from_spreading_into_the_protected_area() {
    let mut s = blank(&[Role::QuarantineSpecialist, Role::Researcher]);
    s.cities[c::NEW_YORK.index()].cubes[Color::Blue as usize] = 3;
    s.supply[Color::Blue as usize] -= 3;
    s.cities[c::WASHINGTON.index()].cubes[Color::Blue as usize] = 3;
    s.supply[Color::Blue as usize] -= 3;
    infect_next(&mut s, &[c::NEW_YORK, c::SYDNEY]);
    must_apply(&mut s, 0, PlayerAction::EndActions);
    // Washington is protected: it neither gains a cube nor breaks out.
    assert_eq!(s.outbreaks, 1);
    assert_eq!(s.cubes_at(c::WASHINGTON, Color::Blue), 3);
}

#[test]
fn medic_prevents_cured_cubes_and_sweeps_on_arrival() {
    let mut s = blank(&[Role::Medic, Role::Researcher]);
    s.cures[Color::Blue.index()] = CureStatus::Cured;
    s.cities[c::CHICAGO.index()].cubes[Color::Blue.index()] = 2;
    s.supply[Color::Blue.index()] -= 2;
    // Medic drives to Chicago and removes everything of the cured color for free.
    let events = must_apply(
        &mut s,
        0,
        PlayerAction::Move {
            target: 0,
            mv: MoveKind::Drive { to: c::CHICAGO },
        },
    );
    assert_eq!(s.cubes_at(c::CHICAGO, Color::Blue), 0);
    assert!(events.contains(&GameEvent::Eradicated { color: Color::Blue }));
    assert_eq!(s.cure(Color::Blue), CureStatus::Eradicated);

    // Now a cured-and-not-yet-eradicated color is blocked in his city.
    let mut s = blank(&[Role::Medic, Role::Researcher]);
    s.cures[Color::Blue.index()] = CureStatus::Cured;
    s.cities[c::MONTREAL.index()].cubes[Color::Blue.index()] = 1; // keeps it from eradicating
    s.supply[Color::Blue.index()] -= 1;
    infect_next(&mut s, &[c::ATLANTA, c::SYDNEY]);
    let events = must_apply(&mut s, 0, PlayerAction::EndActions);
    assert!(events.contains(&GameEvent::Prevented {
        city: c::ATLANTA,
        color: Color::Blue,
        by: PreventedBy::Medic
    }));
}

#[test]
fn eradicated_diseases_do_not_spread() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    s.cures[Color::Black.index()] = CureStatus::Eradicated;
    infect_next(&mut s, &[c::ALGIERS, c::SYDNEY]);
    let events = must_apply(&mut s, 0, PlayerAction::EndActions);
    assert!(events.contains(&GameEvent::Prevented {
        city: c::ALGIERS,
        color: Color::Black,
        by: PreventedBy::Eradicated
    }));
    assert_eq!(s.cubes_at(c::ALGIERS, Color::Black), 0);
}

// ----- Actions ---------------------------------------------------------------

#[test]
fn treat_removes_one_cube_or_all_of_a_cured_disease() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    s.cities[c::ATLANTA.index()].cubes[Color::Blue.index()] = 3;
    s.supply[Color::Blue.index()] -= 3;
    must_apply(&mut s, 0, PlayerAction::Treat { color: Color::Blue });
    assert_eq!(s.cubes_at(c::ATLANTA, Color::Blue), 2);
    assert_eq!(s.actions_left, 3);

    s.cures[Color::Blue.index()] = CureStatus::Cured;
    let events = must_apply(&mut s, 0, PlayerAction::Treat { color: Color::Blue });
    assert_eq!(s.cubes_at(c::ATLANTA, Color::Blue), 0);
    assert!(events.contains(&GameEvent::Eradicated { color: Color::Blue }));

    let err = must_reject(&mut s, 0, PlayerAction::Treat { color: Color::Blue });
    assert_eq!(err.kind, ErrorKind::IllegalAction);
}

#[test]
fn the_medic_treats_everything_even_without_a_cure() {
    let mut s = blank(&[Role::Medic, Role::Scientist]);
    s.cities[c::ATLANTA.index()].cubes[Color::Blue.index()] = 3;
    s.supply[Color::Blue.index()] -= 3;
    must_apply(&mut s, 0, PlayerAction::Treat { color: Color::Blue });
    assert_eq!(s.cubes_at(c::ATLANTA, Color::Blue), 0);
    assert_eq!(s.cure(Color::Blue), CureStatus::Uncured);
}

#[test]
fn movement_costs_follow_the_card_rules() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 0, &city_cards(&["Tokyo", "Atlanta", "Sydney"]));

    // Not connected, no card.
    let err = must_reject(
        &mut s,
        0,
        PlayerAction::Move {
            target: 0,
            mv: MoveKind::Drive { to: c::TOKYO },
        },
    );
    assert_eq!(err.kind, ErrorKind::IllegalAction);
    let err = must_reject(
        &mut s,
        0,
        PlayerAction::Move {
            target: 0,
            mv: MoveKind::Direct { to: c::LONDON },
        },
    );
    assert_eq!(err.kind, ErrorKind::MissingCard);

    must_apply(
        &mut s,
        0,
        PlayerAction::Move {
            target: 0,
            mv: MoveKind::Direct { to: c::TOKYO },
        },
    );
    assert_eq!(s.location(0), c::TOKYO);
    assert!(!s.players[0].hand.contains(&PlayerCard::City(c::TOKYO)));

    // Charter needs the card of the city you are in (Tokyo was just discarded).
    let err = must_reject(
        &mut s,
        0,
        PlayerAction::Move {
            target: 0,
            mv: MoveKind::Charter { to: c::LONDON },
        },
    );
    assert_eq!(err.kind, ErrorKind::MissingCard);

    // Fly back with the Atlanta card from the right city via Direct.
    must_apply(
        &mut s,
        0,
        PlayerAction::Move {
            target: 0,
            mv: MoveKind::Direct { to: c::ATLANTA },
        },
    );
    assert_eq!(s.location(0), c::ATLANTA);
    // Charter from Atlanta now needs the Atlanta card, which was spent.
    let err = must_reject(
        &mut s,
        0,
        PlayerAction::Move {
            target: 0,
            mv: MoveKind::Charter { to: c::LONDON },
        },
    );
    assert_eq!(err.kind, ErrorKind::MissingCard);
    assert_eq!(s.actions_left, 2);
}

#[test]
fn shuttle_and_building_stations() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 0, &city_cards(&["Chicago", "Sydney"]));
    let err = must_reject(&mut s, 0, PlayerAction::BuildStation { remove_from: None });
    assert_eq!(err.kind, ErrorKind::IllegalAction); // Atlanta already has one

    must_apply(
        &mut s,
        0,
        PlayerAction::Move {
            target: 0,
            mv: MoveKind::Drive { to: c::CHICAGO },
        },
    );
    must_apply(&mut s, 0, PlayerAction::BuildStation { remove_from: None });
    assert!(s.has_station(c::CHICAGO));
    assert!(!s.players[0].hand.contains(&PlayerCard::City(c::CHICAGO)));
    must_apply(
        &mut s,
        0,
        PlayerAction::Move {
            target: 0,
            mv: MoveKind::Shuttle { to: c::ATLANTA },
        },
    );
    assert_eq!(s.location(0), c::ATLANTA);
}

#[test]
fn the_sixth_station_can_be_moved_but_a_seventh_cannot_be_added() {
    let mut s = blank(&[Role::OperationsExpert, Role::Scientist]);
    for cid in [c::CHICAGO, c::LONDON, c::TOKYO, c::LIMA, c::CAIRO] {
        s.cities[cid.index()].station = true;
    }
    assert_eq!(s.station_count(), 6);
    s.players[0].location = c::SYDNEY;

    let err = must_reject(&mut s, 0, PlayerAction::BuildStation { remove_from: None });
    assert_eq!(err.kind, ErrorKind::IllegalAction);
    let err = must_reject(
        &mut s,
        0,
        PlayerAction::BuildStation {
            remove_from: Some(c::SYDNEY),
        },
    );
    assert_eq!(err.kind, ErrorKind::IllegalAction);
    must_apply(
        &mut s,
        0,
        PlayerAction::BuildStation {
            remove_from: Some(c::CAIRO),
        },
    );
    assert_eq!(s.station_count(), 6);
    assert!(s.has_station(c::SYDNEY) && !s.has_station(c::CAIRO));
}

#[test]
fn discovering_a_cure_needs_five_cards_four_for_the_scientist() {
    let blue = city_cards(&["Atlanta", "Chicago", "Montréal", "New York", "Washington"]);
    let cure_with = |n: usize| PlayerAction::DiscoverCure {
        color: Color::Blue,
        cards: blue[..n]
            .iter()
            .map(|c| match c {
                PlayerCard::City(x) => *x,
                _ => unreachable!(),
            })
            .collect(),
    };

    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 0, &blue);
    // A cube left on the board keeps the disease from being eradicated.
    s.cities[c::TOKYO.index()].cubes[Color::Blue.index()] = 1;
    s.supply[Color::Blue.index()] -= 1;
    let err = must_reject(&mut s, 0, cure_with(4));
    assert_eq!(err.kind, ErrorKind::IllegalAction);
    must_apply(&mut s, 0, cure_with(5));
    assert_eq!(s.cure(Color::Blue), CureStatus::Cured);
    assert_eq!(s.players[0].hand.len(), 0);
    assert_eq!(s.player_discard.len(), 5);

    // With no cubes of that color left, the cure also eradicates it.
    let mut s = blank(&[Role::Scientist, Role::Researcher]);
    give(&mut s, 0, &blue[..4]);
    must_apply(&mut s, 0, cure_with(4));
    assert_eq!(s.cure(Color::Blue), CureStatus::Eradicated);

    // Needs a research station.
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 0, &blue);
    s.players[0].location = c::CHICAGO;
    let err = must_reject(&mut s, 0, cure_with(5));
    assert_eq!(err.kind, ErrorKind::IllegalAction);
}

#[test]
fn the_fourth_cure_wins_when_the_turn_is_committed() {
    let mut s = blank(&[Role::Scientist, Role::Researcher]);
    for color in [Color::Yellow, Color::Black, Color::Red] {
        s.cures[color.index()] = CureStatus::Cured;
    }
    give(
        &mut s,
        0,
        &city_cards(&["Atlanta", "Chicago", "Montréal", "New York"]),
    );
    let events = must_apply(
        &mut s,
        0,
        PlayerAction::DiscoverCure {
            color: Color::Blue,
            cards: vec![c::ATLANTA, c::CHICAGO, c::MONTREAL, c::NEW_YORK],
        },
    );
    assert!(!events.contains(&GameEvent::Won));
    assert_eq!(s.outcome, None);
    assert!(s.victory_pending());
    let events = must_apply(&mut s, 0, PlayerAction::EndActions);
    assert!(events.contains(&GameEvent::Won));
    assert_eq!(s.outcome, Some(Outcome::Won));
    assert_eq!(
        must_reject(&mut s, 0, PlayerAction::EndActions).kind,
        ErrorKind::GameOver
    );
}

#[test]
fn operations_expert_builds_for_free_and_flies_once_per_turn() {
    let mut s = blank(&[Role::OperationsExpert, Role::Scientist]);
    give(&mut s, 0, &city_cards(&["Tokyo", "Lima"]));
    // From Atlanta's station: spend any city card to go anywhere.
    must_apply(
        &mut s,
        0,
        PlayerAction::Move {
            target: 0,
            mv: MoveKind::OpsExpert {
                to: c::SYDNEY,
                discard: c::TOKYO,
            },
        },
    );
    assert_eq!(s.location(0), c::SYDNEY);
    must_apply(&mut s, 0, PlayerAction::BuildStation { remove_from: None });
    // A station now stands here, but the special move is spent for this turn.
    let err = must_reject(
        &mut s,
        0,
        PlayerAction::Move {
            target: 0,
            mv: MoveKind::OpsExpert {
                to: c::LIMA,
                discard: c::LIMA,
            },
        },
    );
    assert_eq!(err.kind, ErrorKind::IllegalAction);
}

#[test]
fn wrong_player_and_too_many_actions_are_rejected() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    s.cities[c::ATLANTA.index()].cubes[Color::Blue.index()] = 3;
    s.supply[Color::Blue.index()] -= 3;
    s.players[1].location = c::ATLANTA;
    let err = must_reject(&mut s, 1, PlayerAction::Treat { color: Color::Blue });
    assert_eq!(err.kind, ErrorKind::NotYourTurn);
    let err = must_reject(&mut s, 5, PlayerAction::EndActions);
    assert_eq!(err.kind, ErrorKind::UnknownPlayer);

    s.cities[c::ATLANTA.index()].cubes[Color::Blue.index()] = 3;
    for _ in 0..3 {
        must_apply(&mut s, 0, PlayerAction::Treat { color: Color::Blue });
    }
    // Remaining cubes are gone: four actions would need more cubes. Use moves.
    must_apply(
        &mut s,
        0,
        PlayerAction::Move {
            target: 0,
            mv: MoveKind::Drive { to: c::CHICAGO },
        },
    );
    // The fourth action no longer ends the phase by itself: more actions are
    // refused, and the turn passes only after an explicit commit.
    assert_eq!(s.turn, 0);
    assert_eq!(s.actions_left, 0);
    let err = must_reject(&mut s, 0, PlayerAction::Treat { color: Color::Blue });
    assert_eq!(err.kind, ErrorKind::NoActionsLeft);
    must_apply(&mut s, 0, PlayerAction::EndActions);
    assert_eq!(s.turn, 1);
}

// ----- Consent ---------------------------------------------------------------

#[test]
fn the_dispatcher_needs_the_other_players_consent() {
    let mut s = blank(&[Role::Dispatcher, Role::Researcher]);
    let ask = PlayerAction::Move {
        target: 1,
        mv: MoveKind::Drive { to: c::CHICAGO },
    };

    must_apply(&mut s, 0, ask.clone());
    assert_eq!(s.location(1), c::ATLANTA);
    assert_eq!(s.actions_left, 4);
    assert_eq!(
        s.waiting_for(),
        Waiting::Respond {
            player: 1,
            requester: 0
        }
    );
    assert_eq!(
        must_reject(&mut s, 0, PlayerAction::EndActions).kind,
        ErrorKind::WrongPhase
    );
    assert_eq!(
        must_reject(&mut s, 0, PlayerAction::Approve).kind,
        ErrorKind::NotYourTurn
    );

    must_apply(&mut s, 1, PlayerAction::Decline);
    assert!(s.pending.is_none());
    assert_eq!(s.actions_left, 4);

    must_apply(&mut s, 0, ask.clone());
    must_apply(&mut s, 0, PlayerAction::CancelRequest);
    assert!(s.pending.is_none());

    must_apply(&mut s, 0, ask);
    must_apply(&mut s, 1, PlayerAction::Approve);
    assert_eq!(s.location(1), c::CHICAGO);
    assert_eq!(s.actions_left, 3);
}

#[test]
fn the_dispatcher_pays_with_her_own_cards_and_can_join_pawns() {
    let mut s = blank(&[Role::Dispatcher, Role::Researcher]);
    s.players[1].location = c::TOKYO;
    give(&mut s, 0, &city_cards(&["Atlanta"]));

    // Join: any pawn to a city that holds another pawn, free of cards.
    must_apply(
        &mut s,
        0,
        PlayerAction::Move {
            target: 0,
            mv: MoveKind::Join { to: c::TOKYO },
        },
    );
    assert_eq!(s.location(0), c::TOKYO);
    // Charter for pawn 1 from Tokyo needs the Tokyo card in the Dispatcher's hand.
    let err = must_reject(
        &mut s,
        0,
        PlayerAction::Move {
            target: 1,
            mv: MoveKind::Charter { to: c::LONDON },
        },
    );
    assert_eq!(err.kind, ErrorKind::MissingCard);
}

#[test]
fn share_knowledge_requires_consent_and_the_city_card() {
    let mut s = blank(&[Role::Scientist, Role::Medic]);
    give(&mut s, 0, &city_cards(&["Atlanta", "Chicago"]));
    let share = |city: CityId| PlayerAction::ShareKnowledge {
        giver: 0,
        receiver: 1,
        city,
    };
    // Only the card of the shared city can move, unless the giver is the Researcher.
    assert_eq!(
        must_reject(&mut s, 0, share(c::CHICAGO)).kind,
        ErrorKind::IllegalAction
    );
    must_apply(&mut s, 0, share(c::ATLANTA));
    assert!(s.players[1].hand.is_empty());
    must_apply(&mut s, 1, PlayerAction::Approve);
    assert_eq!(s.players[1].hand, city_cards(&["Atlanta"]));
    assert_eq!(s.actions_left, 3);

    // The receiver can also start the exchange.
    give(&mut s, 1, &city_cards(&["Atlanta"]));
    let take = PlayerAction::ShareKnowledge {
        giver: 1,
        receiver: 0,
        city: c::ATLANTA,
    };
    must_apply(&mut s, 0, take);
    assert_eq!(
        s.waiting_for(),
        Waiting::Respond {
            player: 1,
            requester: 0
        }
    );
}

#[test]
fn the_researcher_can_give_any_city_card() {
    let mut s = blank(&[Role::Researcher, Role::Medic]);
    give(&mut s, 0, &city_cards(&["Chicago"]));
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
    assert_eq!(s.players[1].hand, city_cards(&["Chicago"]));
}

#[test]
fn receiving_an_eighth_card_forces_a_discard() {
    let mut s = blank(&[Role::Researcher, Role::Medic]);
    give(&mut s, 0, &city_cards(&["Chicago"]));
    give(
        &mut s,
        1,
        &city_cards(&[
            "Lima", "Taipei", "Tokyo", "Seoul", "Osaka", "Delhi", "Cairo",
        ]),
    );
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
    assert_eq!(s.players[1].hand.len(), 8);
    assert_eq!(s.waiting_for(), Waiting::Discard { player: 1 });
    assert_eq!(
        must_reject(&mut s, 0, PlayerAction::EndActions).kind,
        ErrorKind::WrongPhase
    );
    assert_eq!(
        must_reject(
            &mut s,
            1,
            PlayerAction::Discard {
                card: PlayerCard::City(c::LONDON)
            }
        )
        .kind,
        ErrorKind::MissingCard
    );
    must_apply(
        &mut s,
        1,
        PlayerAction::Discard {
            card: PlayerCard::City(c::LIMA),
        },
    );
    assert!(matches!(s.waiting_for(), Waiting::Actions { player: 0 }));
}

// ----- Draw step and hand limit ------------------------------------------------

#[test]
fn drawing_above_the_limit_forces_a_discard_before_infection() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(
        &mut s,
        0,
        &city_cards(&[
            "Chicago", "London", "Paris", "Essen", "Milan", "Madrid", "Moscow",
        ]),
    );
    s.player_deck = city_cards(&["Sydney", "Taipei", "Lima"]);
    infect_next(&mut s, &[c::ALGIERS, c::CAIRO]);

    must_apply(&mut s, 0, PlayerAction::EndActions);
    assert_eq!(s.players[0].hand.len(), 9);
    assert_eq!(s.waiting_for(), Waiting::Discard { player: 0 });
    assert_eq!(
        s.cubes_at(c::ALGIERS, Color::Black),
        0,
        "infection waits for the discard"
    );

    must_apply(
        &mut s,
        0,
        PlayerAction::Discard {
            card: PlayerCard::City(c::SYDNEY),
        },
    );
    assert_eq!(s.waiting_for(), Waiting::Discard { player: 0 });
    must_apply(
        &mut s,
        0,
        PlayerAction::Discard {
            card: PlayerCard::City(c::TAIPEI),
        },
    );
    assert_eq!(s.cubes_at(c::ALGIERS, Color::Black), 1);
    assert_eq!(s.turn, 1);
}

#[test]
fn an_event_can_be_played_instead_of_discarding() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(
        &mut s,
        0,
        &city_cards(&["Chicago", "London", "Paris", "Essen", "Milan"]),
    );
    give(&mut s, 0, &[PlayerCard::Event(EventKind::OneQuietNight)]);
    s.player_deck = city_cards(&["Sydney", "Taipei"]);
    must_apply(&mut s, 0, PlayerAction::EndActions);
    assert_eq!(s.waiting_for(), Waiting::Discard { player: 0 });
    must_apply(
        &mut s,
        0,
        PlayerAction::PlayEvent {
            play: EventPlay::OneQuietNight,
            source: EventSource::Hand,
        },
    );
    // Back to seven cards, the planned infection is skipped.
    assert_eq!(s.players[0].hand.len(), 7);
    assert!(s.infection_discard.is_empty());
    assert_eq!(s.turn, 1);
}

// ----- Events ------------------------------------------------------------------

#[test]
fn event_windows_open_before_infection_and_can_be_passed() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 1, &[PlayerCard::Event(EventKind::OneQuietNight)]);
    infect_next(&mut s, &[c::ALGIERS, c::CAIRO]);
    must_apply(&mut s, 0, PlayerAction::EndActions);
    assert_eq!(
        s.waiting_for(),
        Waiting::Window {
            kind: WindowKind::BeforeInfect,
            players: vec![1]
        }
    );
    assert_eq!(
        must_reject(&mut s, 0, PlayerAction::PassWindow).kind,
        ErrorKind::WrongPhase
    );
    must_apply(&mut s, 1, PlayerAction::PassWindow);
    assert_eq!(s.cubes_at(c::ALGIERS, Color::Black), 1);
    assert_eq!(s.turn, 1);
}

#[test]
fn one_quiet_night_skips_exactly_one_infection_step() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 1, &[PlayerCard::Event(EventKind::OneQuietNight)]);
    infect_next(&mut s, &[c::ALGIERS, c::CAIRO]);
    must_apply(&mut s, 0, PlayerAction::EndActions);
    must_apply(
        &mut s,
        1,
        PlayerAction::PlayEvent {
            play: EventPlay::OneQuietNight,
            source: EventSource::Hand,
        },
    );
    assert!(s.infection_discard.is_empty());
    assert!(!s.skip_infect);
    assert_eq!(s.turn, 1);

    // The next turn infects normally again.
    must_apply(&mut s, 1, PlayerAction::EndActions);
    assert_eq!(s.infection_discard.len(), 2);
}

#[test]
fn forecast_rearranges_the_top_six_infection_cards() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 1, &[PlayerCard::Event(EventKind::Forecast)]);
    let top: Vec<CityId> = s.infection_deck[..6].to_vec();

    must_apply(
        &mut s,
        1,
        PlayerAction::PlayEvent {
            play: EventPlay::Forecast,
            source: EventSource::Hand,
        },
    );
    assert_eq!(s.waiting_for(), Waiting::Forecast { player: 1 });
    assert_eq!(s.view(Some(1)).forecast, Some(top.clone()));
    assert_eq!(s.view(Some(0)).forecast, None);
    assert_eq!(s.view(None).forecast, None);
    assert_eq!(
        must_reject(&mut s, 0, PlayerAction::EndActions).kind,
        ErrorKind::WrongPhase
    );

    let mut reversed = top.clone();
    reversed.reverse();
    let mut bad = reversed.clone();
    bad[0] = bad[1];
    assert_eq!(
        must_reject(&mut s, 1, PlayerAction::ForecastOrder { order: bad }).kind,
        ErrorKind::IllegalAction
    );
    assert_eq!(
        must_reject(
            &mut s,
            0,
            PlayerAction::ForecastOrder {
                order: reversed.clone()
            }
        )
        .kind,
        ErrorKind::NotYourTurn
    );
    must_apply(
        &mut s,
        1,
        PlayerAction::ForecastOrder {
            order: reversed.clone(),
        },
    );
    assert_eq!(&s.infection_deck[..6], &reversed[..]);
    assert!(s.forecast.is_none());
    assert_eq!(s.infection_deck.len(), 48);
    assert!(
        s.player_discard
            .contains(&PlayerCard::Event(EventKind::Forecast))
    );
}

#[test]
fn government_grant_places_a_station_anywhere() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 1, &[PlayerCard::Event(EventKind::GovernmentGrant)]);
    must_apply(
        &mut s,
        1,
        PlayerAction::PlayEvent {
            play: EventPlay::GovernmentGrant {
                to: c::TOKYO,
                remove_from: None,
            },
            source: EventSource::Hand,
        },
    );
    assert!(s.has_station(c::TOKYO));
    assert_eq!(s.actions_left, 4, "events cost no action");
}

#[test]
fn airlift_needs_consent_to_move_another_players_pawn() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(
        &mut s,
        1,
        &[
            PlayerCard::Event(EventKind::Airlift),
            PlayerCard::Event(EventKind::GovernmentGrant),
        ],
    );
    let play = PlayerAction::PlayEvent {
        play: EventPlay::Airlift {
            target: 0,
            to: c::TOKYO,
        },
        source: EventSource::Hand,
    };
    must_apply(&mut s, 1, play);
    assert_eq!(s.location(0), c::ATLANTA);
    assert!(
        s.players[1]
            .hand
            .contains(&PlayerCard::Event(EventKind::Airlift))
    );
    must_apply(&mut s, 0, PlayerAction::Approve);
    assert_eq!(s.location(0), c::TOKYO);
    assert!(
        !s.players[1]
            .hand
            .contains(&PlayerCard::Event(EventKind::Airlift))
    );
    assert!(
        s.player_discard
            .contains(&PlayerCard::Event(EventKind::Airlift))
    );

    // Moving your own pawn needs no consent.
    give(&mut s, 0, &[PlayerCard::Event(EventKind::Airlift)]);
    must_apply(
        &mut s,
        0,
        PlayerAction::PlayEvent {
            play: EventPlay::Airlift {
                target: 0,
                to: c::LONDON,
            },
            source: EventSource::Hand,
        },
    );
    assert_eq!(s.location(0), c::LONDON);
}

#[test]
fn the_contingency_planner_stores_and_plays_an_event_once() {
    let mut s = blank(&[Role::ContingencyPlanner, Role::Scientist]);
    s.player_discard = vec![PlayerCard::Event(EventKind::Airlift)];
    must_apply(
        &mut s,
        0,
        PlayerAction::TakeEvent {
            event: EventKind::Airlift,
        },
    );
    assert_eq!(s.players[0].stored_event, Some(EventKind::Airlift));
    assert!(s.player_discard.is_empty());
    assert_eq!(s.actions_left, 3);
    assert_eq!(
        must_reject(
            &mut s,
            0,
            PlayerAction::TakeEvent {
                event: EventKind::Forecast
            }
        )
        .kind,
        ErrorKind::IllegalAction
    );

    must_apply(
        &mut s,
        0,
        PlayerAction::PlayEvent {
            play: EventPlay::Airlift {
                target: 0,
                to: c::TOKYO,
            },
            source: EventSource::Stored,
        },
    );
    assert_eq!(s.location(0), c::TOKYO);
    assert_eq!(s.players[0].stored_event, None);
    assert_eq!(s.events_removed, vec![EventKind::Airlift]);
    assert!(
        s.player_discard.is_empty(),
        "stored events leave the game when played"
    );
}

#[test]
fn every_viewer_sees_every_hand_but_not_hidden_state() {
    let mut s = blank(&[Role::Researcher, Role::Scientist]);
    give(&mut s, 0, &city_cards(&["Chicago"]));
    give(&mut s, 1, &city_cards(&["Lima"]));

    for viewer in [Some(0), Some(1), None] {
        let v = s.view(viewer);
        assert_eq!(v.players[0].hand, city_cards(&["Chicago"]));
        assert_eq!(v.players[1].hand, city_cards(&["Lima"]));
        let json = serde_json::to_value(&v).unwrap();
        for secret in ["seed", "rng", "player_deck", "infection_deck", "open_hands"] {
            assert!(json.get(secret).is_none(), "view leaks {secret}");
        }
        assert!(v.forecast.is_none());
    }
}

#[test]
fn legacy_private_hand_configs_still_load_with_public_hands() {
    for legacy in [json!(false), json!(true), json!(null)] {
        let config: GameConfig = serde_json::from_value(json!({
            "players": 2,
            "difficulty": "Standard",
            "seed": "7",
            "open_hands": legacy,
        }))
        .unwrap();
        assert!(
            !serde_json::to_value(&config)
                .unwrap()
                .as_object()
                .unwrap()
                .contains_key("open_hands")
        );
        let game = Game::new(config).unwrap();
        let spectator = game.state().view(None);
        assert!(spectator.players.iter().all(|p| p.hand.len() == 4));
    }
}
