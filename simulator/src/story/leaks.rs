//! Did anything end up on the wire that should not be there?

use super::Story;
use crate::cast::Cast;
use eve_proof_of_identity::{encoding::unb64, identity::Character};
use serde_json::Value;

impl Story {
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
            secrets.push((format!("the character ID of {name}"), id.to_string().into_bytes()));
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
