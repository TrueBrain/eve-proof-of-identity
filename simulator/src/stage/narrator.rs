//! Turns what the protocol reports into steps of the story.

use super::{
    message::{goodbye, proof, ready, reply},
    App, Client, Message, Stage,
};
use crate::story::{short, Step, Story, Tone};
use eve_gq_protocol::{
    encoding::b64,
    handshake::Event,
    messages::{Frame, Sid},
};

impl Stage {
    /// Write down what happened in an app. Returns what it wants to send.
    pub fn tell(&mut self, sid: &Sid, events: Vec<Event>) -> Vec<Message> {
        let client = &self.clients[sid];
        let mut messages = Vec::new();
        let mut closing = None;
        for event in events {
            if let Event::Closed { why, .. } = &event {
                closing = Some(why.clone());
            }
            match event {
                // After closing a session, the only thing left to say is goodbye.
                Event::Send { to, frame } => messages.push(match closing.take() {
                    Some(why) => goodbye(sid.clone(), to, frame, &why),
                    None => step_of_the_handshake(client, sid, to, frame),
                }),
                other => write_down(&mut self.story, &self.lanes[sid], client, other),
            }
        }
        messages
    }
}

fn step_of_the_handshake(client: &Client, from: &Sid, to: Sid, frame: Frame) -> Message {
    let last_proof = client.proofs.last_made.borrow();
    match (&client.app, &frame) {
        (_, Frame::Reply { .. }) => reply(from.clone(), to, frame, &last_proof),
        (App::Member(_), _) => proof(from.clone(), to, frame, &last_proof),
        (App::Boss(_), _) => ready(from.clone(), to, frame),
    }
}

/// An app knows the others by the name of their connection only, until they prove who they are.
fn write_down(story: &mut Story, lane: &str, me: &Client, event: Event) {
    let my_name = me.character.name.as_str();
    let i_am_boss = matches!(me.app, App::Boss(_));
    match event {
        Event::Send { .. } => unreachable!("handled by the caller"),
        Event::KeysAgreed { peer, session } => {
            let title = format!("{my_name} calculates the key for {}", short(&peer));
            let fact = format!("session with {}", short(&peer));
            let explain = if i_am_boss { BOSS_HAS_KEYS } else { MEMBER_HAS_KEYS };
            let step = story.step(lane, Tone::Neutral, &title, explain);
            step.fact(&fact, short(&b64(session.0)));
        }
        Event::ProofChecked { peer, report } => {
            let (tone, verdict) = match report.accepted() {
                Some(_) => (Tone::Good, "accepts"),
                None => (Tone::Bad, "rejects"),
            };
            let title = format!("{my_name} {verdict} the proof of {}", short(&peer));
            story.step(lane, tone, &title, PROOF_CHECKED).checks = report.checks;
        }
        Event::Pending { peer, character } => {
            let title = format!("{} is not in the fleet, says ESI", character.name);
            let step = story.step(lane, Tone::Neutral, &title, PENDING);
            step.fact(&short(&peer), format!("{}, pending", character.name));
        }
        Event::Open { peer, character } if i_am_boss => {
            let title = format!("{my_name} lets {} in", character.name);
            let explain = "The proof is accepted, and ESI lists this character in the fleet.";
            story.step(lane, Tone::Good, &title, explain).fact(&short(&peer), character.name);
        }
        Event::Open { peer, character } => {
            let explain = "Both sides now know who the other is. Texts can go both ways.";
            story
                .step(lane, Tone::Good, &format!("{my_name} is in"), explain)
                .fact(&short(&peer), character.name)
                .fact("status", "connected to the boss");
        }
        Event::Text { peer, text } => {
            let title = format!("{my_name} reads: “{text}”");
            let explain = format!("Decrypted with the key of the session with {}.", short(&peer));
            story.step(lane, Tone::Good, &title, &explain);
        }
        Event::Ignored { peer, why } => {
            went_wrong(story, lane, &format!("{my_name} ignores {}", short(&peer)), &why);
        }
        Event::Closed { peer, why } => {
            let title = format!("{my_name} closes the session with {}", short(&peer));
            let step = went_wrong(story, lane, &title, &why).fact(&short(&peer), "closed");
            match &me.app {
                App::Boss(boss) => {
                    step.fact("failed handshakes", boss.failed_handshakes.to_string())
                }
                App::Member(_) => step.fact("status", "session closed"),
            };
        }
        Event::GaveUp { why } => {
            let title = format!("{my_name} gives up");
            went_wrong(story, lane, &title, &why).fact("status", "gave up");
        }
    }
}

fn went_wrong<'a>(story: &'a mut Story, lane: &str, title: &str, why: &str) -> &'a mut Step {
    story.step(lane, Tone::Bad, title, &format!("Because: {why}."))
}

const BOSS_HAS_KEYS: &str =
    "The boss makes a key share too, and combines it with the other one. The other side gets the \
     same key, but only if they know who the boss is. Both shares, both connections and the room \
     are hashed into the session ID.";

const MEMBER_HAS_KEYS: &str =
    "Combining the boss's key share with its own gives the same key, so it can be decrypted. The \
     member calculates the same session ID.";

const PROOF_CHECKED: &str =
    "Every check has to pass. The GQ check says that the sender holds a token signed by CCP, \
     without ever seeing the signature. The others say that the proof is meant for us, here and now.";

const PENDING: &str =
    "The proof is fine: this really is that character. But ESI does not list it in the fleet. ESI \
     is always a bit behind, so it gets 90 seconds to show up.";
