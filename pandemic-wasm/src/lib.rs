//! WebAssembly bridge for the Pandemic rules core.
//!
//! The browser talks to the engine through a narrow JSON-string API so the
//! TypeScript side owns its own types and no Rust layout leaks across the
//! boundary. All logic lives in [`api`] (plain Rust, unit-tested natively);
//! the `#[wasm_bindgen]` items in `bindings` are thin wrappers.

pub mod api {
    use pandemic_core::bot::{self, Annotation, BotContext, Strategy};
    use pandemic_core::replay::{ReplayBundle, ReplaySeat};
    use pandemic_core::{
        CITIES, CureStatus, Difficulty, Game, GameConfig, GameEvent, GameHistory, Outcome,
        PlayerAction, PlayerId, RuleError,
    };
    use serde::{Deserialize, Serialize};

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

    pub fn review_json(history: &str) -> Result<String, String> {
        let history = serde_json::from_str(history).map_err(|e| format!("Invalid history: {e}"))?;
        serde_json::to_string(&bot::review::analyze(&history)?).map_err(|e| e.to_string())
    }

    /// Static map data: every city with its color, coordinates and neighbors.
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
        /// One entry per logged action: why a bot chose it, if a bot did.
        annotations: Vec<Option<Annotation>>,
    }

    impl LocalGame {
        pub fn new(config_json: &str) -> Result<Self, String> {
            let config: GameConfig =
                serde_json::from_str(config_json).map_err(|e| format!("invalid config: {e}"))?;
            let game = Game::new(config).map_err(|e| e.to_string())?;
            Ok(Self {
                game,
                annotations: Vec::new(),
            })
        }

        pub fn from_history(history_json: &str) -> Result<Self, String> {
            let history: GameHistory =
                serde_json::from_str(history_json).map_err(|e| format!("invalid history: {e}"))?;
            let game = Game::replay(&history).map_err(|e| e.to_string())?;
            let annotations = vec![None; history.actions.len()];
            Ok(Self { game, annotations })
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
            let result = self.game.apply(actor, action);
            if result.is_ok() {
                self.annotations.push(None);
            }
            reply(result)
        }

        pub fn history_json(&self) -> String {
            serde_json::to_string(&self.game.history()).expect("history serializes")
        }

        /// Number of accepted actions (Undo and Reset included).
        pub fn revision(&self) -> u32 {
            u32::try_from(self.game.revision()).unwrap_or(u32::MAX)
        }

        /// The bot seat the game waits on, or `-1`. `bot_seats_json` is a
        /// `bool` per seat.
        pub fn bot_to_act(&self, bot_seats_json: &str) -> i32 {
            let Ok(bots) = serde_json::from_str::<Vec<bool>>(bot_seats_json) else {
                return -1;
            };
            bot::seat_to_act(self.game.state(), &bots)
                .and_then(|p| i32::try_from(p).ok())
                .unwrap_or(-1)
        }

        /// Let the bot in `seat` choose and play one action. Returns the
        /// [`reply`] shape plus `action` and `annotation`.
        pub fn bot_move_json(
            &mut self,
            seat: usize,
            strategy: &str,
            bot_seats_json: &str,
        ) -> String {
            let fail = |message: String| {
                reply(Err(RuleError::new(
                    pandemic_core::ErrorKind::IllegalAction,
                    message,
                )))
            };
            let Some(strategy) = Strategy::from_id(strategy) else {
                return fail(format!("unknown bot strategy {strategy:?}"));
            };
            let Ok(bot_seats) = serde_json::from_str::<Vec<bool>>(bot_seats_json) else {
                return fail("invalid bot seats".into());
            };
            let ctx = BotContext {
                seat,
                strategy,
                action_idx: self.game.revision(),
                bot_seats,
            };
            let Some(decision) = bot::decide(self.game.state(), &ctx) else {
                return fail("the bot has no move".into());
            };
            self.apply_bot(seat, decision.action, decision.annotation)
        }

        /// Play a move a bot chose elsewhere (see [`bot_decide_json`]),
        /// keeping its reasoning for the replay. Same reply as
        /// [`Self::bot_move_json`].
        pub fn apply_bot_json(&mut self, seat: usize, decision_json: &str) -> String {
            match serde_json::from_str::<BotDecision>(decision_json) {
                Ok(d) => self.apply_bot(seat, d.action, d.annotation),
                Err(e) => reply(Err(RuleError::new(
                    pandemic_core::ErrorKind::IllegalAction,
                    format!("invalid bot decision: {e}"),
                ))),
            }
        }

        fn apply_bot(
            &mut self,
            seat: usize,
            action: PlayerAction,
            annotation: Option<Annotation>,
        ) -> String {
            match self.game.apply(seat, action.clone()) {
                Ok(events) => {
                    self.annotations.push(annotation.clone());
                    serde_json::to_string(&BotReply {
                        ok: true,
                        events,
                        action,
                        annotation,
                    })
                    .expect("reply serializes")
                }
                Err(error) => reply(Err(error)),
            }
        }

        /// A replay bundle of the game so far. Deck orders are included only
        /// once it has ended. `seats_json`: `[{"name":..,"bot":"heuristic"|null}]`.
        pub fn replay_bundle_json(&self, seats_json: &str) -> Result<String, String> {
            let seats: Vec<SeatSpec> =
                serde_json::from_str(seats_json).map_err(|e| format!("invalid seats: {e}"))?;
            self.bundle(seats)
        }

        fn bundle(&self, seats: Vec<SeatSpec>) -> Result<String, String> {
            let seats = seats
                .into_iter()
                .enumerate()
                .map(|(seat, s)| {
                    let bot = s.bot.as_deref().and_then(Strategy::from_id);
                    ReplaySeat {
                        seat,
                        display_name: s.name,
                        account_id: None,
                        bot_strategy: bot.map(|b| b.id().to_string()),
                        bot_strategy_version: bot.map(Strategy::version),
                    }
                })
                .collect();
            let bundle = ReplayBundle::build(&self.game.history(), seats, &self.annotations)
                .map_err(|e| e.to_string())?;
            serde_json::to_string(&bundle).map_err(|e| e.to_string())
        }
    }

    #[derive(Serialize)]
    struct BotReply {
        ok: bool,
        events: Vec<GameEvent>,
        action: PlayerAction,
        annotation: Option<Annotation>,
    }

    #[derive(Deserialize)]
    struct SeatSpec {
        name: String,
        #[serde(default)]
        bot: Option<String>,
    }

    #[derive(Serialize)]
    struct BotInfo {
        strategy: &'static str,
        version: u32,
        label: &'static str,
        account: Option<&'static str>,
        description: &'static str,
        default: bool,
    }

    /// The bots a player can seat, default first-class.
    pub fn bots_json() -> String {
        let bots: Vec<BotInfo> = Strategy::OFFERED
            .iter()
            .map(|s| BotInfo {
                strategy: s.id(),
                version: s.version(),
                label: s.label(),
                account: s.account_name(),
                description: s.description(),
                default: *s == Strategy::DEFAULT,
            })
            .collect();
        serde_json::to_string(&bots).expect("bots serialize")
    }

    #[derive(Deserialize)]
    struct SimSpec {
        difficulty: Difficulty,
        /// One strategy id per seat.
        strategies: Vec<String>,
        #[serde(with = "pandemic_core::rng::u64_str")]
        seed: u64,
    }

    #[derive(Serialize)]
    struct SimResult {
        #[serde(with = "pandemic_core::rng::u64_str")]
        seed: u64,
        outcome: Option<Outcome>,
        actions: u64,
        turns: u32,
        cures: usize,
        outbreaks: u8,
        epidemics: u8,
    }

    /// Action cap of a simulated game.
    const SIM_MAX_ACTIONS: usize = 5_000;

    fn sim_setup(spec_json: &str) -> Result<(SimSpec, Vec<Strategy>, GameConfig), String> {
        let spec: SimSpec =
            serde_json::from_str(spec_json).map_err(|e| format!("invalid simulation: {e}"))?;
        let strategies = spec
            .strategies
            .iter()
            .map(|id| Strategy::from_id(id).ok_or_else(|| format!("unknown bot strategy {id:?}")))
            .collect::<Result<Vec<_>, _>>()?;
        let config = GameConfig::new(strategies.len(), spec.difficulty, spec.seed);
        Game::new(config.clone()).map_err(|e| e.to_string())?;
        Ok((spec, strategies, config))
    }

    /// Bots play one whole game: `{"difficulty":..,"strategies":[..],"seed":".."}`.
    pub fn simulate_json(spec_json: &str) -> Result<String, String> {
        let (spec, strategies, config) = sim_setup(spec_json)?;
        let game = bot::play_game(config, &strategies, SIM_MAX_ACTIONS);
        let state = game.state();
        serde_json::to_string(&SimResult {
            seed: spec.seed,
            outcome: state.outcome,
            actions: game.revision(),
            turns: state.turn_number,
            cures: state
                .cures
                .iter()
                .filter(|c| **c != CureStatus::Uncured)
                .count(),
            outbreaks: state.outbreaks,
            epidemics: state.epidemics_drawn,
        })
        .map_err(|e| e.to_string())
    }

    /// Plays the same game as [`simulate_json`] for the same spec, recording
    /// why each bot chose its move, and returns its replay bundle. Bots are
    /// seeded per decision from the game seed, so this reproduces the game
    /// exactly; it mirrors [`bot::play_game`] step for step.
    pub fn simulate_replay_json(spec_json: &str) -> Result<String, String> {
        let (_, strategies, config) = sim_setup(spec_json)?;
        let mut local = LocalGame {
            game: Game::new(config).map_err(|e| e.to_string())?,
            annotations: Vec::new(),
        };
        let bots = vec![true; strategies.len()];
        for _ in 0..SIM_MAX_ACTIONS {
            let Some(seat) = bot::seat_to_act(local.game.state(), &bots) else {
                break;
            };
            let ctx = BotContext {
                seat,
                strategy: strategies[seat],
                action_idx: local.game.revision(),
                bot_seats: bots.clone(),
            };
            let Some(decision) = bot::decide(local.game.state(), &ctx) else {
                break;
            };
            local
                .game
                .apply(seat, decision.action)
                .map_err(|e| e.to_string())?;
            local.annotations.push(decision.annotation);
        }
        let seats: Vec<SeatSpec> = strategies
            .iter()
            .enumerate()
            .map(|(i, s)| SeatSpec {
                name: format!("{} {}", s.label(), i + 1),
                bot: Some(s.id().to_string()),
            })
            .collect();
        local.bundle(seats)
    }

    #[derive(Serialize, Deserialize)]
    pub struct BotDecision {
        /// Revision the decision was made at; a stale one is discarded.
        revision: u64,
        action: PlayerAction,
        annotation: Option<Annotation>,
    }

    /// Choose a bot move without touching any live game, so it can run in a
    /// web worker: the game is rebuilt from `history_json`. Returns
    /// `{"revision":..,"action":..,"annotation":..}`, the same move
    /// [`LocalGame::bot_move_json`] would play.
    pub fn bot_decide_json(
        history_json: &str,
        seat: usize,
        strategy: &str,
        bot_seats_json: &str,
    ) -> Result<String, String> {
        let history: GameHistory =
            serde_json::from_str(history_json).map_err(|e| format!("invalid history: {e}"))?;
        let game = Game::replay(&history).map_err(|e| e.to_string())?;
        let strategy = Strategy::from_id(strategy)
            .ok_or_else(|| format!("unknown bot strategy {strategy:?}"))?;
        let bot_seats: Vec<bool> =
            serde_json::from_str(bot_seats_json).map_err(|_| "invalid bot seats".to_string())?;
        let ctx = BotContext {
            seat,
            strategy,
            action_idx: game.revision(),
            bot_seats,
        };
        let decision = bot::decide(game.state(), &ctx).ok_or("the bot has no move")?;
        serde_json::to_string(&BotDecision {
            revision: game.revision(),
            action: decision.action,
            annotation: decision.annotation,
        })
        .map_err(|e| e.to_string())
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

        /// The worker path (decide from history, then apply) plays exactly the
        /// moves `bot_move_json` would, annotations included.
        #[test]
        fn decisions_from_history_match_bot_move() {
            let config = r#"{"players":3,"difficulty":"Standard","seed":"31"}"#;
            let mut direct = LocalGame::new(config).unwrap();
            let mut worker = LocalGame::new(config).unwrap();
            let seats = "[true,true,true]";
            for step in 0..40 {
                let strategy = ["heuristic", "rollout", "planner"][step % 3];
                let seat = direct.bot_to_act(seats);
                assert!(seat >= 0);
                let seat = seat as usize;
                let decision =
                    bot_decide_json(&worker.history_json(), seat, strategy, seats).unwrap();
                assert_eq!(
                    parse(&decision)["revision"].as_u64().unwrap(),
                    u64::from(worker.revision())
                );
                let a = parse(&direct.bot_move_json(seat, strategy, seats));
                let b = parse(&worker.apply_bot_json(seat, &decision));
                assert_eq!(a, b, "step {step}");
            }
            assert_eq!(direct.history_json(), worker.history_json());
            assert!(bot_decide_json(&worker.history_json(), 0, "nope", seats).is_err());
            assert_eq!(parse(&worker.apply_bot_json(0, "{}"))["ok"], false);
        }

        #[test]
        fn bots_play_seats_and_the_bundle_records_them() {
            let mut g =
                LocalGame::new(r#"{"players":2,"difficulty":"Introductory","seed":"9"}"#).unwrap();
            let bots = "[true,true]";
            for _ in 0..30 {
                let seat = g.bot_to_act(bots);
                assert!(seat >= 0);
                let reply = parse(&g.bot_move_json(seat as usize, "heuristic", bots));
                assert_eq!(reply["ok"], true, "{reply}");
                assert!(reply["action"]["type"].is_string());
            }
            assert_eq!(g.bot_to_act("[false,false]"), -1);
            assert_eq!(
                parse(&g.bot_move_json(0, "nope", bots))["ok"],
                false,
                "unknown strategies are refused"
            );

            let seats = r#"[{"name":"A","bot":"heuristic"},{"name":"B","bot":"rollout"}]"#;
            let bundle = parse(&g.replay_bundle_json(seats).unwrap());
            assert_eq!(bundle["steps"].as_array().unwrap().len(), 31);
            assert_eq!(
                bundle["revealed"], false,
                "a game in progress hides its decks"
            );
            assert_eq!(bundle["header"]["seats"][1]["bot_strategy"], "rollout");
            assert!(
                bundle["steps"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|s| s["annotation"].is_object())
            );

            assert!(parse(&bots_json()).as_array().unwrap().len() >= 2);
            let sim = parse(
                &simulate_json(
                    r#"{"difficulty":"Introductory","strategies":["heuristic","heuristic"],"seed":"3"}"#,
                )
                .unwrap(),
            );
            assert!(sim["outcome"].is_object() || sim["outcome"].is_string());
            assert_eq!(sim["seed"], "3");
            assert!(
                simulate_json(r#"{"difficulty":"Standard","strategies":["x"],"seed":"1"}"#)
                    .is_err()
            );
        }

        #[test]
        fn a_simulated_game_replays_exactly_with_annotations() {
            for (seed, difficulty, lineup) in [
                ("3", "Introductory", r#"["heuristic","heuristic"]"#),
                (
                    "12345678901234567890",
                    "Heroic",
                    r#"["heuristic","random","heuristic"]"#,
                ),
                ("77", "Standard", r#"["rollout","heuristic"]"#),
            ] {
                let spec = format!(
                    r#"{{"difficulty":"{difficulty}","strategies":{lineup},"seed":"{seed}"}}"#
                );
                let sim = parse(&simulate_json(&spec).unwrap());
                let bundle = parse(&simulate_replay_json(&spec).unwrap());
                let steps = bundle["steps"].as_array().unwrap();
                assert_eq!(bundle["seed"], seed);
                assert_eq!(bundle["header"]["outcome"], sim["outcome"], "seed {seed}");
                assert_eq!(steps.len() as u64 - 1, sim["actions"].as_u64().unwrap());
                let last = &steps.last().unwrap()["view_after"];
                assert_eq!(last["outbreaks"], sim["outbreaks"]);
                assert_eq!(
                    bundle["header"]["seats"][0]["bot_strategy"],
                    parse(lineup)[0]
                );
                assert!(steps.iter().any(|s| s["annotation"].is_object()));
            }
            assert!(
                simulate_replay_json(r#"{"difficulty":"Standard","strategies":["x"],"seed":"1"}"#)
                    .is_err()
            );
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

        /// The bot seat the game waits on, or -1. `bot_seats_json`: a bool per seat.
        pub fn bot_to_act(&self, bot_seats_json: &str) -> i32 {
            self.inner.bot_to_act(bot_seats_json)
        }

        /// Let a bot choose and play one action for `seat`.
        pub fn bot_move(&mut self, seat: usize, strategy: &str, bot_seats_json: &str) -> String {
            self.inner.bot_move_json(seat, strategy, bot_seats_json)
        }

        /// Play a move chosen by `bot_decide` (in a worker) for `seat`.
        pub fn apply_bot(&mut self, seat: usize, decision_json: &str) -> String {
            self.inner.apply_bot_json(seat, decision_json)
        }

        /// Replay bundle of the game so far; `seats_json`: `[{"name":..,"bot":..}]`.
        pub fn replay_bundle(&self, seats_json: &str) -> Result<String, JsError> {
            self.inner
                .replay_bundle_json(seats_json)
                .map_err(|e| JsError::new(&e))
        }
    }

    /// Choose a bot move from a game history, without a live game (for web workers).
    #[wasm_bindgen]
    pub fn bot_decide(
        history_json: &str,
        seat: usize,
        strategy: &str,
        bot_seats_json: &str,
    ) -> Result<String, JsError> {
        api::bot_decide_json(history_json, seat, strategy, bot_seats_json)
            .map_err(|e| JsError::new(&e))
    }

    /// The bots a player can seat.
    #[wasm_bindgen]
    pub fn bots_json() -> String {
        api::bots_json()
    }

    /// Bots play one whole game; returns its summary.
    #[wasm_bindgen]
    pub fn simulate(spec_json: &str) -> Result<String, JsError> {
        api::simulate_json(spec_json).map_err(|e| JsError::new(&e))
    }

    #[wasm_bindgen]
    pub fn review(history: &str) -> Result<String, JsError> {
        api::review_json(history).map_err(|e| JsError::new(&e))
    }

    /// The same game as `simulate`, as an annotated replay bundle.
    #[wasm_bindgen]
    pub fn simulate_replay(spec_json: &str) -> Result<String, JsError> {
        api::simulate_replay_json(spec_json).map_err(|e| JsError::new(&e))
    }
}
