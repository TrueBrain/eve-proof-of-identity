//! What happened, step by step, in a form that the web page can show.

mod leaks;

use eve_proof_of_identity::identity::{CharacterId, CheckResult};
use serde::Serialize;
use serde_json::Value;

/// The relay's lane. A character's lane is named after its ID.
pub const RELAY: &str = "relay";
/// The lane of an attacker who is not the relay.
pub const ATTACKER: &str = "attacker";

/// One column in the picture.
#[derive(Clone, Serialize)]
pub struct Lane {
    pub id: String,
    pub name: String,
    pub role: LaneRole,
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LaneRole {
    Boss,
    Member,
    Relay,
    Attacker,
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Neutral,
    /// It was accepted or could be read, whether that is right or not.
    LetThrough,
    /// It was refused, or could not be read.
    Refused,
    /// The end of an attack: it did not work.
    Stopped,
    /// The end of an attack: it worked.
    GotThrough,
}

/// Either a message, or something that one of them does by themselves (`to` is empty).
#[derive(Clone, Serialize)]
pub struct Step {
    pub tone: Tone,
    pub from: String,
    pub to: Vec<String>,
    pub title: String,
    pub explain: String,
    /// Exactly what the relay sees.
    pub wire: Option<Value>,
    /// What is in the encrypted part. Only the two ends can see this.
    pub inside: Option<Value>,
    pub checks: Vec<CheckResult>,
    /// Set if this went on only because a protection is switched off: what it would have noticed.
    pub gap: Option<String>,
    /// What `from` knows after this step: name and value.
    pub facts: Vec<(String, String)>,
}

impl Step {
    pub fn fact(&mut self, name: &str, value: impl Into<String>) -> &mut Step {
        self.facts.push((name.into(), value.into()));
        self
    }
}

#[derive(Clone, Default, Serialize)]
pub struct Story {
    pub lanes: Vec<Lane>,
    pub steps: Vec<Step>,
}

impl Story {
    pub fn lane(&mut self, id: impl Into<String>, name: &str, role: LaneRole) {
        self.lanes.push(Lane { id: id.into(), name: name.into(), role });
    }

    pub fn step(&mut self, who: &str, tone: Tone, title: &str, explain: &str) -> &mut Step {
        self.steps.push(Step {
            tone,
            from: who.into(),
            to: vec![],
            title: title.into(),
            explain: explain.into(),
            wire: None,
            inside: None,
            checks: vec![],
            gap: None,
            facts: vec![],
        });
        self.steps.last_mut().expect("it was just added")
    }
}

/// A long value, cut short for on the screen.
pub fn short(text: &str) -> String {
    match text.char_indices().nth(10) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.into(),
    }
}

pub fn lane_of(character: CharacterId) -> String {
    character.to_string()
}
