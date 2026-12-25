//! The kinds of messages that go over the relay, and what to tell about them.

use crate::story::short;
use eve_proof_of_identity::{
    encoding::unb64,
    messages::{Frame, Sid},
};
use serde_json::{json, Value};

/// A frame on its way, with what to tell about it.
#[derive(Clone)]
pub struct Message {
    pub from: Sid,
    /// Empty: everyone in the room.
    pub to: Option<Sid>,
    pub frame: Frame,
    pub title: String,
    pub explain: String,
    /// What is in the encrypted part.
    pub inside: Option<Value>,
}

impl Message {
    /// For another title or explanation than the usual one.
    pub fn titled(mut self, title: &str, explain: &str) -> Message {
        self.title = title.into();
        self.explain = explain.into();
        self
    }
}

pub fn hello(from: Sid, frame: Frame) -> Message {
    let title = "Hello: is the boss here?".into();
    let explain =
        "A fresh key share, for everyone in the room. It is made with the PAKE: it depends \
         on who the boss is, but it looks random to anyone who does not know that.";
    Message { from, to: None, frame, title, explain: explain.into(), inside: None }
}

pub fn reply(from: Sid, to: Sid, frame: Frame, proof: &str) -> Message {
    let explain =
        "The boss proves first, so that members only reveal themselves to the real boss. \
         The proof is encrypted: you can only read it if you know who the boss is.";
    let title = "Reply: key share and the boss's proof";
    encrypted(from, to, frame, open_proof(proof)).titled(title, explain)
}

pub fn proof(from: Sid, to: Sid, frame: Frame, proof: &str) -> Message {
    let explain =
        "The boss is real, so now the member proves who they are. Bound to this session, \
         and to the role of member.";
    encrypted(from, to, frame, open_proof(proof)).titled("The member's proof", explain)
}

pub fn ready(from: Sid, to: Sid, frame: Frame) -> Message {
    let inside = json!({ "type": "ready" });
    encrypted(from, to, frame, inside).titled("Ready: you are in", "The handshake is done.")
}

pub fn text(from: Sid, to: Sid, frame: Frame, text: &str) -> Message {
    let explain = "The boss encrypts a text for every member separately. The relay sees who sends \
         something to whom, and roughly how long it is.";
    let inside = json!({ "type": "text", "text": text });
    encrypted(from, to, frame, inside).titled("An encrypted text", explain)
}

pub fn goodbye(from: Sid, to: Sid, frame: Frame, why: &str) -> Message {
    let explain = "Tells the other side that this session is over, so that nobody keeps waiting.";
    let inside = json!({ "type": "goodbye", "why": why });
    encrypted(from, to, frame, inside).titled("Goodbye", explain)
}

fn encrypted(from: Sid, to: Sid, frame: Frame, inside: Value) -> Message {
    let (title, explain) = (String::new(), String::new());
    Message { from, to: Some(to), frame, title, explain, inside: Some(inside) }
}

/// A proof in readable form.
pub fn open_proof(proof: &str) -> Value {
    let read = |b64: &str| serde_json::from_slice::<Value>(&unb64(b64)?).ok();
    let mut parts = proof.split('.');
    let mut part = || parts.next().unwrap_or_default();
    let (header, payload, gq) = (part(), part(), part());
    let mut header = read(header).unwrap_or_default();
    let original = header["kid"].as_str().and_then(read);
    header["kid"] = json!({ "the original header": original });
    json!({
        "header": header,
        "payload, as signed by the EVE SSO": read(payload),
        "GQ proof, instead of the signature": format!("{} ({} characters)", short(gq), gq.len()),
    })
}
