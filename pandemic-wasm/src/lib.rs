//! WebAssembly bridge for the Pandemic rules core.
//!
//! The browser talks to the engine through a narrow JSON-string API so the
//! TypeScript side owns its own types and no Rust layout leaks across the
//! boundary. All logic lives in [`api`] (plain Rust, unit-tested natively);
//! the `#[wasm_bindgen]` items in `bindings` are thin wrappers.

pub mod api {
    use pandemic_core::{
        CITIES, Game, GameConfig, GameEvent, GameHistory, PlayerAction, PlayerId, RuleError,
    };
    use serde::Serialize;

    #[derive(Serialize)]
    struct CityDto {
        id: u8,
        name: &'static str,
        color: pandemic_core::Color,
        country: &'static str,
        population: u32,
        density: u32,
        lat: f32,
        lon: f32,
        adjacent: Vec<pandemic_core::CityId>,
    }

    /// Static map data: every city with its color, coordinates and neighbours.
    pub fn map_json() -> String {
        let cities: Vec<CityDto> = CITIES
            .iter()
            .map(|c| CityDto {
                id: c.id.0,
                name: c.name,
                color: c.color,
                country: c.country,
                population: c.population,
                density: c.density,
                lat: c.lat,
                lon: c.lon,
                adjacent: c.adjacent.to_vec(),
            })
            .collect();
        serde_json::to_string(&cities).expect("city table serializes")
    }

    /// `-1` (or anything out of range) means a spectator.
    fn viewer_of(viewer: i32) -> Option<PlayerId> {
        usize::try_from(viewer).ok()
    }

    #[derive(Serialize)]
    #[serde(untagged)]
    enum Reply {
        Ok { ok: bool, events: Vec<GameEvent> },
        Err { ok: bool, error: RuleError },
    }

    fn reply(result: Result<Vec<GameEvent>, RuleError>) -> String {
        let reply = match result {
            Ok(events) => Reply::Ok { ok: true, events },
            Err(error) => Reply::Err { ok: false, error },
        };
        serde_json::to_string(&reply).expect("reply serializes")
    }

    /// A local (pass-and-play / offline) game held in the browser.
    pub struct LocalGame {
        game: Game,
    }

    impl LocalGame {
        pub fn new(config_json: &str) -> Result<Self, String> {
            let config: GameConfig =
                serde_json::from_str(config_json).map_err(|e| format!("invalid config: {e}"))?;
            let game = Game::new(config).map_err(|e| e.to_string())?;
            Ok(Self { game })
        }

        pub fn from_history(history_json: &str) -> Result<Self, String> {
            let history: GameHistory =
                serde_json::from_str(history_json).map_err(|e| format!("invalid history: {e}"))?;
            let game = Game::replay(&history).map_err(|e| e.to_string())?;
            Ok(Self { game })
        }

        pub fn view_json(&self, viewer: i32) -> String {
            serde_json::to_string(&self.game.state().view(viewer_of(viewer)))
                .expect("view serializes")
        }

        /// Setup events. They hold nothing secret: hands are public.
        pub fn start_events_json(&self) -> String {
            serde_json::to_string(self.game.start_events()).expect("events serialize")
        }

        /// Run an action and return `{"ok":true,"events":[..]}` or
        /// `{"ok":false,"error":{"kind":..,"message":..}}`.
        pub fn apply_json(&mut self, actor: usize, action_json: &str) -> String {
            let action: PlayerAction = match serde_json::from_str(action_json) {
                Ok(a) => a,
                Err(e) => {
                    return reply(Err(RuleError::new(
                        pandemic_core::ErrorKind::IllegalAction,
                        format!("invalid action: {e}"),
                    )));
                }
            };
            reply(self.game.apply(actor, action))
        }

        pub fn history_json(&self) -> String {
            serde_json::to_string(&self.game.history()).expect("history serializes")
        }

        /// Number of accepted actions (Undo and Reset included).
        pub fn revision(&self) -> u32 {
            u32::try_from(self.game.revision()).unwrap_or(u32::MAX)
        }
    }

    /// Turn-rules revision stamped on saved histories; older saves are refused
    /// by [`LocalGame::from_history`] with a "made with older turn rules" error.
    pub fn rules_rev() -> u32 {
        GameHistory::RULES_REV
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use serde_json::Value;

        fn parse(s: &str) -> Value {
            serde_json::from_str(s).unwrap()
        }

        #[test]
        fn map_has_every_city_once() {
            let map = parse(&map_json());
            let cities = map.as_array().unwrap();
            assert_eq!(cities.len(), 48);
            assert_eq!(cities[1]["name"], "Atlanta");
            assert!(cities[1]["adjacent"].as_array().unwrap().len() >= 3);
        }

        #[test]
        fn new_game_view_and_actions_round_trip() {
            let mut g =
                LocalGame::new(r#"{"players":2,"difficulty":"Standard","seed":"42"}"#).unwrap();
            let turn = parse(&g.view_json(-1))["turn"].as_i64().unwrap() as i32;
            let other = 1 - turn;
            let view = parse(&g.view_json(turn));
            assert_eq!(view["viewer"], turn);
            assert_eq!(
                view["players"][turn as usize]["hand"]
                    .as_array()
                    .unwrap()
                    .len(),
                4
            );
            assert_eq!(
                view["players"][other as usize]["hand"]
                    .as_array()
                    .unwrap()
                    .len(),
                4,
                "hands are public"
            );
            assert!(view.get("seed").is_none());
            assert!(!view["legal"].as_array().unwrap().is_empty());
            assert!(
                parse(&g.view_json(other))["legal"]
                    .as_array()
                    .unwrap()
                    .is_empty()
            );

            let spectator = parse(&g.view_json(-1));
            assert!(spectator["viewer"].is_null());
            assert!(spectator.get("seed").is_none());
            assert!(
                spectator["players"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|p| p["hand"].as_array().unwrap().len() == 4)
            );
            assert!(spectator["legal"].as_array().unwrap().is_empty());

            let ok = parse(&g.apply_json(turn as usize, r#"{"type":"EndActions"}"#));
            assert_eq!(ok["ok"], true);
            assert!(ok["events"].as_array().unwrap().len() > 1);

            // Replaying the exported history reproduces the same position.
            let again = LocalGame::from_history(&g.history_json()).unwrap();
            assert_eq!(again.view_json(0), g.view_json(0));
        }

        #[test]
        fn undo_and_old_saves_are_handled() {
            let mut g =
                LocalGame::new(r#"{"players":2,"difficulty":"Standard","seed":"42"}"#).unwrap();
            let turn = parse(&g.view_json(-1))["turn"].as_i64().unwrap() as usize;
            assert_eq!(g.revision(), 0);
            let legal = parse(&g.view_json(turn as i32))["legal"].clone();
            let mv = legal
                .as_array()
                .unwrap()
                .iter()
                .find(|a| a["type"] == "Move")
                .unwrap()
                .to_string();
            assert_eq!(parse(&g.apply_json(turn, &mv))["ok"], true);
            let view = parse(&g.view_json(turn as i32));
            assert_eq!(view["plan"]["undoable"], 1);
            assert_eq!(view["plan"]["next_undo"]["actor"], turn);
            assert_eq!(view["victory_pending"], false);
            let undone = parse(&g.apply_json(turn, r#"{"type":"Undo"}"#));
            assert_eq!(undone["events"][0]["type"], "PlanUndone");
            assert_eq!(parse(&g.view_json(turn as i32))["actions_left"], 4);
            assert_eq!(g.revision(), 2);

            assert_eq!(rules_rev(), GameHistory::RULES_REV);
            let history = g.history_json();
            assert_eq!(
                parse(&history)["rules"].as_u64().unwrap() as u32,
                rules_rev()
            );
            assert!(LocalGame::from_history(&history).is_ok());
            let old = history.replace(&format!("\"rules\":{},", rules_rev()), "");
            let err = LocalGame::from_history(&old).err().unwrap();
            assert!(err.contains("older turn rules"), "{err}");
        }

        #[test]
        fn bad_input_is_reported_not_panicked() {
            assert!(LocalGame::new("nonsense").is_err());
            assert!(LocalGame::new(r#"{"players":9,"difficulty":"Standard","seed":1}"#).is_err());
            let mut g =
                LocalGame::new(r#"{"players":2,"difficulty":"Heroic","seed":"7"}"#).unwrap();
            let turn = parse(&g.view_json(-1))["turn"].as_i64().unwrap() as usize;
            let bad = parse(&g.apply_json(turn, r#"{"type":"Fly"}"#));
            assert_eq!(bad["ok"], false);
            let wrong_turn = parse(&g.apply_json(1 - turn, r#"{"type":"EndActions"}"#));
            assert_eq!(wrong_turn["ok"], false);
            assert_eq!(wrong_turn["error"]["kind"], "NotYourTurn");
        }

        #[test]
        fn draws_are_public_even_for_legacy_private_configs() {
            let mut g = LocalGame::new(
                r#"{"players":2,"difficulty":"Standard","seed":"5","open_hands":false}"#,
            )
            .unwrap();
            let turn = parse(&g.view_json(-1))["turn"].as_i64().unwrap() as usize;
            let applied = parse(&g.apply_json(turn, r#"{"type":"EndActions"}"#));
            let draws: Vec<&Value> = applied["events"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e["type"] == "CardDrawn")
                .collect();
            assert!(!draws.is_empty());
            assert!(draws.iter().all(|e| e["card"].is_object()));
        }
    }
}

mod bindings {
    use super::api;
    use wasm_bindgen::prelude::*;

    /// JSON map data for every city.
    #[wasm_bindgen]
    pub fn map_json() -> String {
        api::map_json()
    }

    /// Turn-rules revision of saved histories; older saves cannot be loaded.
    #[wasm_bindgen]
    pub fn rules_rev() -> u32 {
        api::rules_rev()
    }

    /// A game kept in browser memory.
    #[wasm_bindgen]
    pub struct WasmGame {
        inner: api::LocalGame,
    }

    #[wasm_bindgen]
    impl WasmGame {
        /// `config_json`: `{"players":3,"difficulty":"Standard","seed":"123"}`.
        #[wasm_bindgen(constructor)]
        pub fn new(config_json: &str) -> Result<WasmGame, JsError> {
            api::LocalGame::new(config_json)
                .map(|inner| WasmGame { inner })
                .map_err(|e| JsError::new(&e))
        }

        pub fn from_history(history_json: &str) -> Result<WasmGame, JsError> {
            api::LocalGame::from_history(history_json)
                .map(|inner| WasmGame { inner })
                .map_err(|e| JsError::new(&e))
        }

        /// `viewer` is a seat index, or -1 for a spectator.
        pub fn view(&self, viewer: i32) -> String {
            self.inner.view_json(viewer)
        }

        pub fn start_events(&self) -> String {
            self.inner.start_events_json()
        }

        pub fn apply(&mut self, actor: usize, action_json: &str) -> String {
            self.inner.apply_json(actor, action_json)
        }

        pub fn history(&self) -> String {
            self.inner.history_json()
        }

        /// Number of accepted actions, Undo and Reset included.
        pub fn revision(&self) -> u32 {
            self.inner.revision()
        }
    }
}
