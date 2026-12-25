//! What the web page can call. Everything goes in and out as JSON.

use crate::{attacks, cast::Cast, settings::Settings, simulation::Simulation};
use serde::Deserialize;
use serde_json::json;
use wasm_bindgen::prelude::*;

type Json = Result<String, JsError>;

#[wasm_bindgen]
pub struct Simulator {
    simulation: Simulation,
    /// How far the simulation's clock is ahead of the real one, because of "wait 90 seconds".
    ahead: u64,
}

#[wasm_bindgen]
impl Simulator {
    /// With made-up characters.
    pub fn simulated(settings: &str) -> Result<Simulator, JsError> {
        Simulator::new(Cast::simulated(), settings)
    }

    /// With characters that logged in with the EVE SSO. `tokens` is a list of access tokens.
    pub fn real(
        jwks: &str,
        client_id: &str,
        tokens: &str,
        settings: &str,
    ) -> Result<Simulator, JsError> {
        let cast = Cast::real(jwks, client_id, parse(tokens)?, now()).map_err(error)?;
        Simulator::new(cast, settings)
    }

    fn new(cast: Cast, settings: &str) -> Result<Simulator, JsError> {
        let simulation = Simulation::new(cast, parse(settings)?, now());
        Ok(Simulator {
            simulation,
            ahead: 0,
        })
    }

    /// Do one thing, see [`crate::simulation::Action`]. Returns the steps that this led to.
    pub fn act(&mut self, action: &str) -> Json {
        self.simulation.stage.now = now() + self.ahead;
        let steps_before = self.simulation.stage.story.steps.len();
        self.simulation.act(parse(action)?).map_err(error)?;
        self.ahead = self.simulation.stage.now.saturating_sub(now());

        let story = &self.simulation.stage.story;
        Ok(json!({
            "lanes": story.lanes,
            "steps": story.steps[steps_before..],
            "leaks": story.leaks(&self.simulation.cast),
        })
        .to_string())
    }

    /// Who is where. For drawing the buttons.
    pub fn status(&self) -> String {
        self.simulation.status().to_string()
    }

    /// Real tokens have to be replaced every 20 minutes.
    pub fn replace_token(&mut self, token: String) -> Result<(), JsError> {
        self.simulation
            .cast
            .replace_token(token, now())
            .map_err(error)
    }

    /// Run an attack, on a stage of its own. It does not touch the fleet you are playing with.
    pub fn attack(&self, id: &str, settings: &str) -> Json {
        let settings: Settings = parse(settings)?;
        let outcome = attacks::run(id, &self.simulation.cast, &settings, now()).map_err(error)?;
        Ok(json!(outcome).to_string())
    }
}

/// The list of attacks.
#[wasm_bindgen]
pub fn attacks() -> String {
    json!(attacks::ATTACKS).to_string()
}

fn now() -> u64 {
    (js_sys::Date::now() / 1000.0) as u64
}

fn parse<T: for<'a> Deserialize<'a>>(json: &str) -> Result<T, JsError> {
    serde_json::from_str(json).map_err(|e| error(e.to_string()))
}

fn error(message: String) -> JsError {
    JsError::new(&message)
}
