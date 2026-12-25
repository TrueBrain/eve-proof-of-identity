//! What happened, step by step, in a form that the web page can show.

use crate::cast::Cast;
use eve_gq_protocol::{
    encoding::unb64,
    proof::{Character, CharacterId, CheckResult},
};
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
    Good,
    Bad,
    /// Done by an attacker.
    Evil,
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
        self.lanes.push(Lane {
            id: id.into(),
            name: name.into(),
            role,
        });
    }

    pub fn is_evil(&self, lane: &str) -> bool {
        let mut lanes = self.lanes.iter();
        lanes.any(|known| known.id == lane && known.role == LaneRole::Attacker)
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
            facts: vec![],
        });
        self.steps.last_mut().expect("it was just added")
    }

    /// Search everything that went over the wire for what should never be there: names, character
    /// IDs and token signatures. Also looks inside base64, however deep.
    pub fn leaks(&self, cast: &Cast) -> Vec<String> {
        let mut seen = Vec::new();
        for wire in self.steps.iter().filter_map(|step| step.wire.as_ref()) {
            collect_text(wire, &mut seen);
        }
        let mut secrets = Vec::new();
        for Character { id, name } in &cast.characters {
            secrets.push((format!("the name of {name}"), name.as_bytes().to_vec()));
            secrets.push((
                format!("the character ID of {name}"),
                id.to_string().into_bytes(),
            ));
        }
        for token in cast.used_tokens.borrow().iter() {
            let signature = token.rsplit('.').next().unwrap_or_default();
            secrets.push(("a token signature".into(), signature.as_bytes().to_vec()));
            secrets.extend(unb64(signature).map(|bytes| ("a token signature".into(), bytes)));
        }
        secrets.retain(|(_, secret)| seen.iter().any(|text| contains(text, secret)));
        let mut leaks: Vec<String> = secrets.into_iter().map(|(what, _)| what).collect();
        leaks.dedup();
        leaks
    }
}

fn collect_text(value: &Value, out: &mut Vec<Vec<u8>>) {
    match value {
        Value::String(text) => read_everything(text.as_bytes(), out),
        Value::Number(number) => out.push(number.to_string().into_bytes()),
        Value::Array(items) => items.iter().for_each(|item| collect_text(item, out)),
        Value::Object(fields) => fields.values().for_each(|field| collect_text(field, out)),
        Value::Bool(_) | Value::Null => {}
    }
}

/// The text itself, everything in there that decodes as base64, and so on for what comes out of it.
fn read_everything(text: &[u8], out: &mut Vec<Vec<u8>>) {
    let decode = |text: &[u8]| unb64(std::str::from_utf8(text).ok()?);
    // Search one long piece of base64 only in decoded form. In kilobytes of random letters, a short
    // name shows up by chance sooner or later.
    if text.len() < 100 || decode(text).is_none() {
        out.push(text.to_vec());
    }
    let is_base64 = |byte: &u8| byte.is_ascii_alphanumeric() || b"-_".contains(byte);
    for piece in text.split(|byte| !is_base64(byte)) {
        if let Some(decoded) = decode(piece).filter(|decoded| !decoded.is_empty()) {
            read_everything(&decoded, out);
        }
    }
}

fn contains(text: &[u8], secret: &[u8]) -> bool {
    !secret.is_empty() && text.windows(secret.len()).any(|window| window == secret)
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
