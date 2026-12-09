//! What the engine is waiting for and what each player may do about it.

use serde::{Deserialize, Serialize};

use crate::action::*;
use crate::state::*;
use crate::types::*;

/// An event card a player could play right now; its parameters are free-form for
/// the client (any pawn / any city for Airlift, and so on) and validated on submit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventOffer {
    pub event: EventKind,
    pub source: EventSource,
}

fn combinations(items: &[CityId], k: usize) -> Vec<Vec<CityId>> {
    fn go(
        items: &[CityId],
        k: usize,
        start: usize,
        cur: &mut Vec<CityId>,
        out: &mut Vec<Vec<CityId>>,
    ) {
        if cur.len() == k {
            out.push(cur.clone());
            return;
        }
        for i in start..items.len() {
            cur.push(items[i]);
            go(items, k, i + 1, cur, out);
            cur.pop();
        }
    }
    let mut out = Vec::new();
    go(items, k, 0, &mut Vec::new(), &mut out);
    out
}

impl GameState {
    pub fn waiting_for(&self) -> Waiting {
        if let Some(outcome) = self.outcome {
            Waiting::Finished { outcome }
        } else if let Some(f) = &self.forecast {
            Waiting::Forecast { player: f.player }
        } else if let Some(p) = &self.pending {
            Waiting::Respond {
                player: p.responder,
                requester: p.requester,
            }
        } else if let Some(player) = self.forced_discard {
            Waiting::Discard { player }
        } else if let Some(w) = &self.window {
            Waiting::Window {
                kind: w.kind,
                players: w.awaiting.clone(),
            }
        } else {
            Waiting::Actions { player: self.turn }
        }
    }

    /// Event cards `player` may play right now.
    pub fn event_offers(&self, player: PlayerId) -> Vec<EventOffer> {
        if self.outcome.is_some() || self.pending.is_some() || self.forecast.is_some() {
            return Vec::new();
        }
        let intensify_only =
            matches!(&self.window, Some(w) if w.kind == WindowKind::EpidemicIntensify);
        let mut out = Vec::new();
        for kind in EventKind::ALL {
            if intensify_only && kind != EventKind::ResilientPopulation {
                continue;
            }
            if kind == EventKind::OneQuietNight && self.skip_infect {
                continue;
            }
            if kind == EventKind::ResilientPopulation && self.infection_discard.is_empty() {
                continue;
            }
            if self.players[player].hand.contains(&PlayerCard::Event(kind)) {
                out.push(EventOffer {
                    event: kind,
                    source: EventSource::Hand,
                });
            }
            if self.players[player].stored_event == Some(kind) {
                out.push(EventOffer {
                    event: kind,
                    source: EventSource::Stored,
                });
            }
        }
        out
    }

    /// Every action `player` may submit right now, fully expanded.
    pub fn legal_actions(&self, player: PlayerId) -> Vec<PlayerAction> {
        self.collect_legal(player, false)
    }

    /// Like [`legal_actions`](Self::legal_actions) but without the free-form event
    /// plays (see [`event_offers`](Self::event_offers)), one Operations Expert
    /// representative per destination, and only the shared city's card when taking
    /// from a teammate. This is
    /// what clients receive.
    pub fn compact_legal_actions(&self, player: PlayerId) -> Vec<PlayerAction> {
        self.collect_legal(player, true)
    }

    fn collect_legal(&self, player: PlayerId, compact: bool) -> Vec<PlayerAction> {
        let mut out = Vec::new();
        if self.outcome.is_some() || player >= self.players.len() {
            return out;
        }
        let mut push = |action: PlayerAction, out: &mut Vec<PlayerAction>| {
            if self.check(player, &action).is_ok() {
                out.push(action);
            }
        };

        if self.pending.is_some() {
            for a in [
                PlayerAction::Approve,
                PlayerAction::Decline,
                PlayerAction::CancelRequest,
            ] {
                push(a, &mut out);
            }
            return out;
        }
        if let Some(f) = &self.forecast {
            push(
                PlayerAction::ForecastOrder {
                    order: f.cards.clone(),
                },
                &mut out,
            );
            return out;
        }

        push(PlayerAction::PassWindow, &mut out);
        let hand = self.players[player].hand.clone();
        for card in &hand {
            push(PlayerAction::Discard { card: *card }, &mut out);
        }

        if !compact {
            self.expand_event_plays(player, &mut push, &mut out);
        }

        push(PlayerAction::EndActions, &mut out);
        push(PlayerAction::Undo, &mut out);
        push(PlayerAction::Reset, &mut out);
        let n = self.players.len();
        let role = self.role(player);
        let my_cards: Vec<CityId> = hand
            .iter()
            .filter_map(|c| match c {
                PlayerCard::City(id) => Some(*id),
                _ => None,
            })
            .collect();

        let targets: Vec<PlayerId> = if role == Role::Dispatcher {
            (0..n).collect()
        } else {
            vec![player]
        };
        for target in targets {
            for to in CityId::all() {
                let mut kinds = vec![
                    MoveKind::Drive { to },
                    MoveKind::Direct { to },
                    MoveKind::Charter { to },
                    MoveKind::Shuttle { to },
                    MoveKind::Join { to },
                ];
                if role == Role::OperationsExpert && target == player {
                    let discards: &[CityId] = if compact {
                        my_cards.get(..1).unwrap_or(&[])
                    } else {
                        &my_cards
                    };
                    for d in discards {
                        kinds.push(MoveKind::OpsExpert { to, discard: *d });
                    }
                }
                for mv in kinds {
                    push(PlayerAction::Move { target, mv }, &mut out);
                }
            }
        }

        push(PlayerAction::BuildStation { remove_from: None }, &mut out);
        for city in CityId::all().filter(|c| self.has_station(*c)) {
            push(
                PlayerAction::BuildStation {
                    remove_from: Some(city),
                },
                &mut out,
            );
        }
        for color in Color::ALL {
            push(PlayerAction::Treat { color }, &mut out);
        }

        for other in (0..n).filter(|o| *o != player) {
            for city in &my_cards {
                push(
                    PlayerAction::ShareKnowledge {
                        giver: player,
                        receiver: other,
                        city: *city,
                    },
                    &mut out,
                );
            }
            let other_cards: Vec<CityId> = if compact {
                vec![self.location(other)]
            } else {
                self.players[other]
                    .hand
                    .iter()
                    .filter_map(|c| match c {
                        PlayerCard::City(id) => Some(*id),
                        _ => None,
                    })
                    .collect()
            };
            for city in other_cards {
                push(
                    PlayerAction::ShareKnowledge {
                        giver: other,
                        receiver: player,
                        city,
                    },
                    &mut out,
                );
            }
        }

        for color in Color::ALL {
            let of_color = self.city_cards_of_color(player, color);
            for cards in combinations(&of_color, self.cards_for_cure(player)) {
                push(PlayerAction::DiscoverCure { color, cards }, &mut out);
            }
        }
        for event in EventKind::ALL {
            push(PlayerAction::TakeEvent { event }, &mut out);
        }
        out
    }

    fn expand_event_plays(
        &self,
        player: PlayerId,
        push: &mut impl FnMut(PlayerAction, &mut Vec<PlayerAction>),
        out: &mut Vec<PlayerAction>,
    ) {
        for offer in self.event_offers(player) {
            let source = offer.source;
            let mut plays: Vec<EventPlay> = Vec::new();
            match offer.event {
                EventKind::Airlift => {
                    for target in 0..self.players.len() {
                        for to in CityId::all() {
                            plays.push(EventPlay::Airlift { target, to });
                        }
                    }
                }
                EventKind::Forecast => plays.push(EventPlay::Forecast),
                EventKind::OneQuietNight => plays.push(EventPlay::OneQuietNight),
                EventKind::GovernmentGrant => {
                    for to in CityId::all() {
                        plays.push(EventPlay::GovernmentGrant {
                            to,
                            remove_from: None,
                        });
                        for from in CityId::all().filter(|c| self.has_station(*c)) {
                            plays.push(EventPlay::GovernmentGrant {
                                to,
                                remove_from: Some(from),
                            });
                        }
                    }
                }
                EventKind::ResilientPopulation => {
                    for city in &self.infection_discard {
                        plays.push(EventPlay::ResilientPopulation { city: *city });
                    }
                }
            }
            for play in plays {
                push(PlayerAction::PlayEvent { play, source }, out);
            }
        }
    }
}
