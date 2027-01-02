//! Retrospective, pre-draw turn search. No bot identity, result or future draws
//! enter the evaluation. All scores are Planner board units, higher is better.
use super::{
    determinize, heuristic, planner,
    planner_eval::{Weights, evaluate},
};
use crate::{
    replay::{label, plan_summary},
    rng::GameRng,
    *,
};
use serde::Serialize;

#[derive(Default, Serialize)]
pub struct Review {
    pub moves: Vec<Choice>,
    pub draws: usize,
    pub matches: usize,
    pub expected: f64,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Choice {
    pub grade: &'static str,
    pub step: usize,
    pub turn: u32,
    pub seat: usize,
    pub played: String,
    pub alternative: String,
    pub gap: f64,
    pub reason: String,
}

struct Line {
    state: GameState,
    score: f64,
    path: Vec<PlayerAction>,
}

impl Line {
    fn extend(&self, seat: usize, a: PlayerAction) -> Option<Self> {
        let state = if a == PlayerAction::EndActions {
            self.state.clone()
        } else {
            planner::step(&self.state, seat, &a, &Weights::DEFAULT)?
        };
        let mut path = self.path.clone();
        path.push(a);
        Some(Self {
            score: evaluate(&state, &Weights::DEFAULT),
            state,
            path,
        })
    }
}

// Search the actual first action and competitors separately so the played
// line gets a continuation even if the beam would have pruned it immediately.
fn best(mut lines: Vec<Line>, seat: usize) -> Option<Line> {
    let mut best = None;
    for _ in 0..6 {
        lines.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut next = vec![];
        for line in lines.into_iter().take(6) {
            let s = &line.state;
            if s.actions_left > 0
                && !s.victory_pending()
                && line.path[0] != PlayerAction::EndActions
            {
                next.extend(
                    heuristic::action_candidates(s, seat, &|_| true)
                        .into_iter()
                        .filter_map(|a| line.extend(seat, a)),
                );
            }
            if best.as_ref().is_none_or(|b: &Line| line.score > b.score) {
                best = Some(line);
            }
        }
        if next.is_empty() {
            break;
        }
        lines = next;
    }
    best
}

fn grade(gap: f64, setup: bool) -> &'static str {
    if gap.abs() <= 20. {
        "Close"
    } else if gap <= -150. && setup {
        "Brilliant"
    } else if gap <= -60. {
        "Great"
    } else if gap < 0. {
        "Best"
    } else if gap < 60. {
        "Inaccuracy"
    } else if gap < 150. {
        "Mistake"
    } else {
        "Blunder"
    }
}

fn compare(s: &GameState, seat: usize, a: &PlayerAction, step: usize) -> Option<Choice> {
    if !matches!(s.waiting_for(),Waiting::Actions{player} if player==seat)
        || s.victory_pending()
        || s.actions_left == 0
        || !matches!(
            a,
            PlayerAction::Move { .. }
                | PlayerAction::BuildStation { .. }
                | PlayerAction::Treat { .. }
                | PlayerAction::ShareKnowledge { .. }
                | PlayerAction::DiscoverCure { .. }
                | PlayerAction::TakeEvent { .. }
                | PlayerAction::EndActions
        )
    {
        return None;
    }
    let mut world = determinize(s, &mut GameRng::new(17));
    world.config.seed = 0;
    let root = Line {
        state: world,
        score: 0.,
        path: vec![],
    };
    let first = root.extend(seat, a.clone())?;
    let alternatives: Vec<_> = heuristic::action_candidates(&root.state, seat, &|_| true)
        .into_iter()
        .filter(|other| other != a)
        .filter_map(|other| root.extend(seat, other))
        .collect();
    let setup = alternatives
        .iter()
        .any(|line| line.score > first.score + 20.);
    let played = best(vec![first], seat)?;
    let alt = best(alternatives, seat)?;
    let summary = |line: &Line| {
        if line.path[0] == PlayerAction::EndActions {
            label(&root.state, seat, a)
        } else {
            plan_summary(&root.state, seat, &line.path)
        }
    };
    let gap = alt.score - played.score;
    let reason = explain(&played.state, &alt.state);
    Some(Choice {
        grade: grade(gap, setup),
        step,
        turn: s.turn_number,
        seat,
        played: summary(&played),
        alternative: summary(&alt),
        gap,
        reason,
    })
}

// Effect of removing each group of weights (some weights interact).
fn explain(a: &GameState, b: &GameState) -> String {
    let groups = [
        (0..2, "cures and eradication"),
        (2..10, "cube pressure and outbreak risk"),
        (10..11, "position near infected cities"),
        (11..17, "cards and access to cures"),
        (17..19, "research stations"),
        (19..21, "events and hand limits"),
        (21..22, "access to a station"),
    ];
    let diff = evaluate(a, &Weights::DEFAULT) - evaluate(b, &Weights::DEFAULT);
    let (delta, why) = groups
        .into_iter()
        .map(|(range, why)| {
            let mut w = Weights::DEFAULT;
            for i in range {
                w.0[i] = 0.;
            }
            (diff - (evaluate(a, &w) - evaluate(b, &w)), why)
        })
        .max_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
        .unwrap();
    if delta.abs() < 1. {
        return "Both lines leave a similar position.".into();
    }
    format!(
        "{} scores better for {why} ({:.0} points).",
        if delta > 0. {
            "The played line"
        } else {
            "The alternative"
        },
        delta.abs()
    )
}

impl Review {
    // Condition on city draws. Their unordered pool follows from public cards;
    // update it after each reveal, even within a two-card draw.
    fn luck(&mut self, s: &GameState, events: &[GameEvent]) {
        let mut pool: Vec<_> = s
            .player_deck
            .iter()
            .filter_map(|c| {
                if let PlayerCard::City(id) = c {
                    Some(*id)
                } else {
                    None
                }
            })
            .collect();
        let mut added: Vec<CityId> = vec![];
        for e in events {
            if let GameEvent::CardDrawn {
                player,
                card: PlayerCard::City(id),
            } = e
            {
                let hit = |c: &CityId| {
                    let color = c.color();
                    let n = s.city_cards_of_color(*player, color).len()
                        + added.iter().filter(|x| x.color() == color).count();
                    !s.cure(color).is_cured() && (2..s.cards_for_cure(*player)).contains(&n)
                };
                self.draws += 1;
                self.matches += usize::from(hit(id));
                self.expected += pool.iter().filter(|c| hit(c)).count() as f64 / pool.len() as f64;
                pool.retain(|c| c != id);
                added.push(*id);
            }
        }
    }
}

pub fn analyze(h: &GameHistory) -> Result<Review, String> {
    if h.rules != GameHistory::RULES_REV
        || h.config.policy != PlayerCountPolicy::HOUSE
        || h.actions.len() > 5000
    {
        return Err("Unsupported history".into());
    }
    let mut game = Game::new(h.config.clone()).map_err(|e| e.to_string())?;
    let mut review = Review::default();
    let mut staged = None;
    let mut checkpoints = vec![];
    for (i, log) in h.actions.iter().enumerate() {
        let before = game.state().clone();
        let events = game
            .apply(log.actor, log.action.clone())
            .map_err(|e| e.to_string())?;
        let after = game.state();
        review.luck(&before, &events);
        let choice = compare(&before, log.actor, &log.action, i + 1);
        match log.action {
            PlayerAction::Undo => review
                .moves
                .truncate(checkpoints.pop().ok_or("Missing undo")?),
            PlayerAction::Reset => {
                if let Some(&n) = checkpoints.first() {
                    review.moves.truncate(n);
                }
                checkpoints.clear();
            }
            _ => {
                if after.plan().len() > before.plan().len() {
                    checkpoints.push(review.moves.len());
                }
                if after.plan().is_empty() {
                    checkpoints.clear();
                }
                if after.pending.is_some() {
                    staged = choice;
                } else if log.action == PlayerAction::Approve {
                    review.moves.extend(staged.take());
                } else {
                    staged = None;
                    review.moves.extend(choice);
                }
            }
        }
    }
    if game.state().outcome.is_none() {
        return Err("Finish the game first".into());
    }
    Ok(review)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grades_reward_setups_only_for_large_projected_gains() {
        assert_eq!(grade(-150., true), "Brilliant");
        assert_eq!(grade(-150., false), "Great");
        assert_eq!(grade(-60., true), "Great");
        assert_eq!(grade(-21., false), "Best");
        assert_eq!(grade(-20., true), "Close");
        assert_eq!(grade(20., false), "Close");
        assert_eq!(grade(21., false), "Inaccuracy");
        assert_eq!(grade(60., false), "Mistake");
        assert_eq!(grade(150., false), "Blunder");
    }

    #[test]
    fn cure_beats_stopping_and_luck_uses_conditional_odds() {
        let game = Game::new(GameConfig::new(2, Difficulty::Standard, 2)).unwrap();
        let mut s = game.state().clone();
        let seat = s.turn;
        let color = Color::Blue;
        let cards: Vec<_> = CityId::all()
            .filter(|c| c.color() == color)
            .take(s.cards_for_cure(seat))
            .collect();
        s.players[seat].hand = cards.iter().copied().map(PlayerCard::City).collect();
        s.actions_left = 1;
        let cure = PlayerAction::DiscoverCure {
            color,
            cards: cards.clone(),
        };
        assert!(s.check(seat, &cure).is_ok());
        assert!(compare(&s, seat, &cure, 1).unwrap().gap < -20.);
        assert!(compare(&s, seat, &PlayerAction::EndActions, 1).unwrap().gap > 20.);

        s.players[seat].hand.truncate(2);
        let other = CityId::all().find(|c| c.color() != color).unwrap();
        s.player_deck = vec![PlayerCard::City(cards[2]), PlayerCard::City(other)];
        let mut report = Review::default();
        report.luck(
            &s,
            &[GameEvent::CardDrawn {
                player: seat,
                card: s.player_deck[0],
            }],
        );
        assert_eq!((report.draws, report.matches, report.expected), (1, 1, 0.5));
    }

    #[test]
    fn hidden_orders_rng_and_seed_do_not_affect_advice() {
        let game = Game::new(GameConfig::new(2, Difficulty::Standard, 12)).unwrap();
        let s = game.state();
        let mut other = s.clone();
        other.player_deck.reverse();
        other.infection_deck.reverse();
        other.rng = GameRng::new(9001);
        other.config.seed = 42;
        let a = heuristic::action_candidates(s, s.turn, &|_| true).remove(0);
        let choice = compare(s, s.turn, &a, 1).unwrap();
        assert_eq!(choice, compare(&other, s.turn, &a, 1).unwrap());
        assert!(!choice.alternative.is_empty());
        assert!(analyze(&game.history()).is_err());
    }

    #[test]
    fn undo_and_reset_remove_tentative_choices() {
        let mut h = bot::play_game(
            GameConfig::new(2, Difficulty::Standard, 4),
            &[bot::Strategy::Heuristic; 2],
            5000,
        )
        .history();
        let original = analyze(&h).unwrap();
        let game = Game::new(h.config.clone()).unwrap();
        let actor = game.state().turn;
        let action = heuristic::action_candidates(game.state(), actor, &|_| true).remove(0);
        h.actions.splice(
            0..0,
            [
                action.clone(),
                PlayerAction::Undo,
                action,
                PlayerAction::Reset,
            ]
            .into_iter()
            .map(|action| LoggedAction { actor, action }),
        );
        let mut new = analyze(&h).unwrap();
        assert!(new.draws > 0 && new.expected <= new.draws as f64);
        assert_eq!(new.expected, original.expected);
        assert!(!new.moves.is_empty());
        for m in &mut new.moves {
            m.step -= 4;
        }
        assert_eq!(new.moves, original.moves);
    }
}
