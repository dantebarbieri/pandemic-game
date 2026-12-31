//! Friendly names for bot seats. The strategy stays on the seat itself, so a
//! name never says which bot plays. The frontend's `bot-names.ts` has the same
//! list for games on one device.

/// Given out in this order.
pub const NAMES: [&str; 16] = [
    "Mia", "Leo", "Zoe", "Max", "Eva", "Sam", "Ivy", "Kai", "Ben", "Ana", "Theo", "Nia", "Finn",
    "Lily", "Omar", "Ruby",
];

/// The first name that is not `taken`; numbered ("Mia 2") once all are used.
pub fn pick(taken: impl Fn(&str) -> bool) -> String {
    (1..)
        .flat_map(|round| {
            NAMES.iter().map(move |name| match round {
                1 => name.to_string(),
                n => format!("{name} {n}"),
            })
        })
        .find(|name| !taken(name))
        .expect("the names never run out")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_in_order_and_are_numbered_when_all_are_taken() {
        assert_eq!(pick(|_| false), "Mia");
        assert_eq!(pick(|n| n == "Mia"), "Leo");
        assert_eq!(pick(|n| NAMES.contains(&n)), "Mia 2");
    }
}
