//! Role-preference house rule: each seat lists the roles it would accept and
//! the seed picks a conflict-free assignment.
//!
//! Among every way to give each seat a different role, only those that satisfy
//! the most seats are kept, and one of them is drawn uniformly. So when every
//! seat can get a role from its own list, each such assignment is equally
//! likely (overlapping lists are treated fairly), and a seat that lists a
//! single role gets it whenever that is possible. When no assignment satisfies
//! everyone, as many seats as possible are satisfied and the rest get random
//! roles that are not in use. An empty list means "any role".

use crate::rng::GameRng;
use crate::types::Role;

/// Whether `role` is acceptable to a seat with these preferences.
pub fn accepts(preferences: &[Role], role: Role) -> bool {
    preferences.is_empty() || preferences.contains(&role)
}

/// One distinct role per seat, drawn with `rng` as described in the module docs.
/// `preferences.len()` must not exceed the number of roles.
pub fn assign_roles(preferences: &[Vec<Role>], rng: &mut GameRng) -> Vec<Role> {
    let n = preferences.len();
    assert!(n <= Role::ALL.len(), "more seats than roles");
    let mut best_score = 0;
    let mut best: Vec<Vec<Role>> = Vec::new();
    let mut current = Vec::with_capacity(n);
    let mut used = [false; Role::ALL.len()];
    enumerate(
        preferences,
        &mut current,
        &mut used,
        0,
        &mut best_score,
        &mut best,
    );
    let pick = rng.below(best.len());
    best.swap_remove(pick)
}

/// Every injective seat → role map, in a fixed order, keeping the top scorers.
fn enumerate(
    preferences: &[Vec<Role>],
    current: &mut Vec<Role>,
    used: &mut [bool; 7],
    score: usize,
    best_score: &mut usize,
    best: &mut Vec<Vec<Role>>,
) {
    let seat = current.len();
    if seat == preferences.len() {
        if score > *best_score {
            *best_score = score;
            best.clear();
        }
        if score == *best_score {
            best.push(current.clone());
        }
        return;
    }
    // Even satisfying every remaining seat cannot reach the best so far.
    if score + (preferences.len() - seat) < *best_score {
        return;
    }
    for (i, role) in Role::ALL.iter().enumerate() {
        if used[i] {
            continue;
        }
        used[i] = true;
        current.push(*role);
        let gain = usize::from(accepts(&preferences[seat], *role));
        enumerate(preferences, current, used, score + gain, best_score, best);
        current.pop();
        used[i] = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Role::*;
    use std::collections::HashMap;

    fn draws(prefs: &[Vec<Role>], seeds: u64) -> HashMap<Vec<Role>, usize> {
        let mut seen = HashMap::new();
        for seed in 0..seeds {
            let roles = assign_roles(prefs, &mut GameRng::new(seed));
            *seen.entry(roles).or_default() += 1;
        }
        seen
    }

    #[test]
    fn overlapping_lists_never_share_a_role_and_are_fair() {
        let prefs = vec![vec![Medic, Dispatcher], vec![Dispatcher, Scientist]];
        let seen = draws(&prefs, 3000);
        // Valid: (M,D) (M,S) (D,S).
        assert_eq!(seen.len(), 3, "{seen:?}");
        for (roles, count) in &seen {
            assert_ne!(roles[0], roles[1]);
            assert!(prefs[0].contains(&roles[0]) && prefs[1].contains(&roles[1]));
            assert!((800..1200).contains(count), "{roles:?}: {count}");
        }
    }

    #[test]
    fn a_single_choice_is_honored_whenever_possible() {
        let prefs = vec![vec![Researcher], vec![], vec![Researcher, Medic]];
        for seed in 0..500 {
            let roles = assign_roles(&prefs, &mut GameRng::new(seed));
            assert_eq!(roles[0], Researcher);
            assert_eq!(roles[2], Medic);
            assert!(![Researcher, Medic].contains(&roles[1]));
        }
    }

    #[test]
    fn impossible_lists_satisfy_as_many_seats_as_possible() {
        let prefs = vec![vec![Medic], vec![Medic], vec![Scientist]];
        let seen = draws(&prefs, 2000);
        for roles in seen.keys() {
            let satisfied = (0..3).filter(|s| accepts(&prefs[*s], roles[*s])).count();
            assert_eq!(satisfied, 2, "{roles:?}");
            assert_eq!(roles[2], Scientist);
            let mut sorted = roles.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(sorted.len(), 3);
        }
        let first_gets_medic = seen
            .iter()
            .filter(|(r, _)| r[0] == Medic)
            .map(|(_, c)| c)
            .sum::<usize>();
        assert!(
            (800..1200).contains(&first_gets_medic),
            "{first_gets_medic}"
        );
    }

    #[test]
    fn six_seats_with_no_preferences_cover_many_assignments() {
        let prefs = vec![Vec::new(); 6];
        let seen = draws(&prefs, 200);
        assert!(seen.len() > 150);
    }
}
