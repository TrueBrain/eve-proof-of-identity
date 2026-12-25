//! What the web page can call. Everything goes in and out as JSON.

use crate::{attacks, cast::Cast, protections::Protections, simulation::Simulation};
use serde::Deserialize;
use serde_json::json;
use wasm_bindgen::prelude::*;

type Json = Result<String, JsError>;

#[wasm_bindgen]
pub struct Simulator {
    simulation: Simulation,
}

#[wasm_bindgen]
impl Simulator {
    /// With made-up characters.
    pub fn simulated() -> Simulator {
        Simulator { simulation: Simulation::new(Cast::simulated(), now()) }
    }

    /// With characters that logged in with the EVE SSO. `tokens` is a list of access tokens.
    pub fn real(jwks: &str, client_id: &str, tokens: &str) -> Result<Simulator, JsError> {
        let cast = Cast::real(jwks, client_id, parse(tokens)?, now()).map_err(error)?;
        Ok(Simulator { simulation: Simulation::new(cast, now()) })
    }

    /// Do one thing, see [`crate::simulation::Action`]. Returns the steps that this led to.
    pub fn act(&mut self, action: &str) -> Json {
        let steps_before = self.simulation.stage.story.steps.len();
        self.simulation.act(parse(action)?, now()).map_err(error)?;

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
        self.simulation.cast.replace_token(token, now()).map_err(error)
    }

    /// Run an attack, on a stage of its own. It does not touch the fleet you are playing with.
    /// `is_protected`: with everything in place, or without the one thing that stops this attack.
    pub fn attack(&self, id: &str, is_protected: bool) -> Json {
        let attack = attacks::all().find(|attack| attack.id == id);
        let attack = attack.ok_or_else(|| error("no such attack".into()))?;
        let protections = match is_protected {
            true => Some(Protections::default()),
            false => attack.without_guard(),
        };
        let protections = protections.ok_or_else(|| error("cannot be switched off".into()))?;
        let cast = &self.simulation.cast;
        let outcome = attacks::run(attack, cast, protections, now()).map_err(error)?;
        Ok(json!(outcome).to_string())
    }
}

/// The attacks, in groups.
#[wasm_bindgen]
pub fn attacks() -> String {
    json!(attacks::GROUPS).to_string()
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
