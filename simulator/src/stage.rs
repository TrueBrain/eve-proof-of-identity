//! One relay with the apps that are connected to it. It runs the real protocol code, and writes
//! down everything that happens.

use crate::{
    relay::Relay,
    settings::WeakenedProofs,
    story::{lane_of, short, Story, Tone, RELAY},
};
use eve_gq_protocol::{
    boss::Boss,
    encoding::{b64, unb64},
    event::{Context, Event},
    member::Member,
    proof::{Character, CharacterId},
    room::Room,
    wire::{Frame, FromRelay, Sid, ToRelay},
};
use rand_core::OsRng;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub enum App {
    Boss(Boss),
    Member(Member),
}

/// The app of one character.
pub struct Client {
    pub character: Character,
    pub app: App,
    pub proofs: WeakenedProofs,
}

/// A frame on its way, with what to tell about it.
#[derive(Clone)]
pub struct Message {
    pub from: Sid,
    /// Empty: everyone in the room.
    pub to: Option<Sid>,
    pub frame: Frame,
    pub title: String,
    pub explain: String,
    pub inside: Option<Value>,
}

#[derive(Default)]
pub struct Stage {
    pub story: Story,
    /// Seconds since 1970.
    pub now: u64,
    pub clients: BTreeMap<Sid, Client>,
    relay: Relay,
    /// Whose connection is this? Only we know that, the relay does not.
    lanes: BTreeMap<Sid, String>,
}

impl Stage {
    pub fn new(now: u64) -> Stage {
        Stage {
            now,
            ..Stage::default()
        }
    }

    /// Connect to the relay, and join a room.
    pub fn connect(&mut self, lane: &str, room: &Room) -> Sid {
        let FromRelay::Welcome { sid } = self.relay.connect() else {
            unreachable!("a connection starts with a welcome");
        };
        self.lanes.insert(sid.clone(), lane.into());
        self.relay.receive(&sid, join(room));
        sid
    }

    fn start_app(&mut self, who: &Character, room: &Room) -> Sid {
        let lane = lane_of(who.id);
        let sid = self.connect(&lane, room);
        let step = self.story.step(
            &lane,
            Tone::Neutral,
            &format!("{} connects and joins the room", who.name),
            "The app asks ESI which fleet it is in, and who the boss is. It hashes the fleet ID into a \
             room name, so everyone in this fleet ends up in the same room. The relay gives the \
             connection a random name.",
        );
        step.to = vec![RELAY.into()];
        step.wire = Some(json!(join(room)));
        step.fact("connection", short(&sid))
            .fact("room", short(&b64(room.id)))
            .fact("boss, says ESI", room.boss.to_string())
            .fact("status", "in the room");
        sid
    }

    pub fn start_boss(
        &mut self,
        who: &Character,
        room: Room,
        members: BTreeSet<CharacterId>,
        proofs: WeakenedProofs,
    ) -> Sid {
        let sid = self.start_app(who, &room);
        let app = App::Boss(Boss::new(room, sid.clone(), members));
        self.clients.insert(
            sid.clone(),
            Client {
                character: who.clone(),
                app,
                proofs,
            },
        );
        sid
    }

    /// Returns the hello, which still has to be sent.
    pub fn start_member(
        &mut self,
        who: &Character,
        room: Room,
        proofs: WeakenedProofs,
    ) -> (Sid, Message) {
        let sid = self.start_app(who, &room);
        let mut ctx = Context {
            proofs: &proofs,
            now: self.now,
            rng: &mut OsRng,
        };
        let (member, frame) = Member::new(room, sid.clone(), &mut ctx);
        let app = App::Member(member);
        self.clients.insert(
            sid.clone(),
            Client {
                character: who.clone(),
                app,
                proofs,
            },
        );
        (sid.clone(), hello(sid, frame))
    }

    pub fn disconnect(&mut self, sid: &Sid) {
        self.clients.remove(sid);
        for (receiver, _) in self.relay.disconnect(sid) {
            let Some(client) = self.clients.get_mut(&receiver) else {
                continue;
            };
            let events = match &mut client.app {
                App::Boss(boss) => boss.gone(sid),
                App::Member(member) => member.gone(sid),
            };
            self.tell(&receiver, events);
        }
    }

    /// Send messages over an honest relay, and everything that follows from them, until it is quiet.
    pub fn run(&mut self, messages: impl IntoIterator<Item = Message>) {
        let mut queue = VecDeque::from_iter(messages);
        while let Some(message) = queue.pop_front() {
            let send = ToRelay::Send {
                to: message.to.clone(),
                frame: message.frame.clone(),
            };
            let deliveries = self.relay.receive(&message.from, send);
            let lanes = deliveries
                .iter()
                .map(|(sid, _)| self.lanes[sid].clone())
                .collect();
            self.show(&message, lanes);
            for (receiver, _) in deliveries {
                queue.extend(self.deliver(&receiver, &message.from, &message.frame));
            }
        }
    }

    /// Write down that a message went to these lanes. Does not deliver it.
    pub fn show(&mut self, message: &Message, to: Vec<String>) {
        let from = self.lanes[&message.from].clone();
        let tone = match self.story.is_evil(&from) {
            true => Tone::Evil,
            false => Tone::Neutral,
        };
        let step = self
            .story
            .step(&from, tone, &message.title, &message.explain);
        step.to = to;
        step.fact("connection", short(&message.from));
        step.inside = message.inside.clone();
        step.wire = Some(json!(ToRelay::Send {
            to: message.to.clone(),
            frame: message.frame.clone()
        }));
    }

    /// Hand a frame to an app. Returns what the app wants to send in response.
    pub fn deliver(&mut self, to: &Sid, from: &Sid, frame: &Frame) -> Vec<Message> {
        let Some(client) = self.clients.get_mut(to) else {
            return vec![];
        };
        let mut ctx = Context {
            proofs: &client.proofs,
            now: self.now,
            rng: &mut OsRng,
        };
        let events = match &mut client.app {
            App::Boss(boss) => boss.receive(from, frame, &mut ctx),
            App::Member(member) => member.receive(from, frame, &mut ctx),
        };
        self.tell(to, events)
    }

    /// Type a text into someone's app.
    pub fn say(&mut self, sid: &Sid, text: &str) -> Vec<Message> {
        let Some(client) = self.clients.get_mut(sid) else {
            return vec![];
        };
        let events = match &mut client.app {
            App::Boss(boss) => boss.say(text),
            App::Member(member) => member.say(text).into_iter().collect(),
        };
        let frames = events.into_iter().filter_map(|event| match event {
            Event::Send { to, frame } => Some((to, frame)),
            _ => None,
        });
        frames
            .map(|(to, frame)| self::text(sid.clone(), to, frame, text))
            .collect()
    }

    /// Write down what happened in an app. Returns what it wants to send.
    pub fn tell(&mut self, sid: &Sid, events: Vec<Event>) -> Vec<Message> {
        let mut messages = Vec::new();
        let mut closing = None;
        for event in events {
            match event {
                // After closing a session, the only thing left to say is goodbye.
                Event::Send { to, frame } => messages.push(match closing.take() {
                    Some(why) => goodbye(sid.clone(), to, frame, why),
                    None => self.message(sid, to, frame),
                }),
                other => {
                    if let Event::Closed { why, .. } = &other {
                        closing = Some(why.clone());
                    }
                    self.tell_event(sid, other);
                }
            }
        }
        messages
    }

    fn message(&self, from: &Sid, to: Sid, frame: Frame) -> Message {
        let client = &self.clients[from];
        let last_proof = client.proofs.last_made.borrow().clone();
        match (&client.app, &frame) {
            (_, Frame::Reply { .. }) => reply(from.clone(), to, frame, &last_proof),
            (App::Member(_), _) => proof(from.clone(), to, frame, &last_proof),
            (App::Boss(_), _) => ready(from.clone(), to, frame),
        }
    }

    fn tell_event(&mut self, sid: &Sid, event: Event) {
        let me = &self.clients[sid];
        let my_name = me.character.name.as_str();
        let i_am_boss = matches!(me.app, App::Boss(_));
        let lane = &self.lanes[sid];
        let story = &mut self.story;
        // An app knows the others by the name of their connection only, until they prove who they are.
        match event {
            Event::Send { .. } => unreachable!("handled by the caller"),
            Event::KeysAgreed { peer, session } => {
                let explain = match i_am_boss {
                    true => {
                        "The boss makes a key share too, and combines it with the other one. The \
                             other side gets the same key, but only if they know who the boss is. \
                             Both shares, both connections and the room are hashed into the session \
                             ID."
                    }
                    false => {
                        "Combining the boss's key share with its own gives the same key, so it \
                              can be decrypted. The member calculates the same session ID."
                    }
                };
                let title = format!("{my_name} calculates the key for {}", short(&peer));
                let session = short(&b64(session.0));
                story
                    .step(lane, Tone::Neutral, &title, explain)
                    .fact(&format!("session with {}", short(&peer)), session);
            }
            Event::ProofChecked { peer, report } => {
                let accepted = report.accepted().is_some();
                let title = match accepted {
                    true => format!("{my_name} accepts the proof of {}", short(&peer)),
                    false => format!("{my_name} rejects the proof of {}", short(&peer)),
                };
                let explain = "Every check has to pass. The GQ check says that the sender holds a \
                               token signed by CCP, without ever seeing the signature. The others \
                               say that the proof is meant for us, here and now.";
                let tone = if accepted { Tone::Good } else { Tone::Bad };
                story.step(lane, tone, &title, explain).checks = report.checks;
            }
            Event::Pending { peer, character } => {
                let title = format!("{} is not in the fleet, says ESI", character.name);
                let explain = "The proof is fine: this really is that character. But ESI does not \
                               list it in the fleet. ESI is always a bit behind, so it gets 90 \
                               seconds to show up.";
                story
                    .step(lane, Tone::Neutral, &title, explain)
                    .fact(&short(&peer), format!("{}, pending", character.name));
            }
            Event::Open { peer, character } => {
                let title = match i_am_boss {
                    true => format!("{my_name} lets {} in", character.name),
                    false => format!("{my_name} is in"),
                };
                let explain = match i_am_boss {
                    true => "The proof is accepted, and ESI lists this character in the fleet.",
                    false => "Both sides now know who the other is. Texts can go both ways.",
                };
                let step = story.step(lane, Tone::Good, &title, explain);
                step.fact(&short(&peer), character.name);
                if !i_am_boss {
                    step.fact("status", "connected to the boss");
                }
            }
            Event::Text { peer, text } => {
                let title = format!("{my_name} reads: “{text}”");
                let explain = format!(
                    "Decrypted with the key of the session with {}.",
                    short(&peer)
                );
                story.step(lane, Tone::Good, &title, &explain);
            }
            Event::Ignored { peer, why } => {
                let title = format!("{my_name} ignores {}", short(&peer));
                story.step(lane, Tone::Bad, &title, &format!("Because: {why}."));
            }
            Event::Closed { peer, why } => {
                let title = format!("{my_name} closes the session with {}", short(&peer));
                let step = story.step(lane, Tone::Bad, &title, &format!("Because: {why}."));
                step.fact(&short(&peer), "closed");
                match &me.app {
                    App::Boss(boss) => {
                        step.fact("failed handshakes", boss.failed_handshakes.to_string())
                    }
                    App::Member(_) => step.fact("status", "session closed"),
                };
            }
            Event::GaveUp { why } => {
                let title = format!("{my_name} gives up");
                story
                    .step(lane, Tone::Bad, &title, &format!("Because: {why}."))
                    .fact("status", "gave up");
            }
        }
    }
}

fn join(room: &Room) -> ToRelay {
    ToRelay::Join { room: b64(room.id) }
}

// The kinds of messages, and what to tell about them.

pub fn hello(from: Sid, frame: Frame) -> Message {
    Message {
        from,
        to: None,
        frame,
        title: "Hello: is the boss here?".into(),
        explain:
            "A fresh key share, for everyone in the room. It is made with the PAKE: it depends \
                  on who the boss is, but it looks random to anyone who does not know that."
                .into(),
        inside: None,
    }
}

pub fn reply(from: Sid, to: Sid, frame: Frame, proof: &str) -> Message {
    Message {
        from,
        to: Some(to),
        frame,
        title: "Reply: key share and the boss's proof".into(),
        explain: "The boss proves first, so that members only reveal themselves to the real boss. \
                  The proof is encrypted: you can only read it if you know who the boss is."
            .into(),
        inside: Some(open_proof(proof)),
    }
}

pub fn proof(from: Sid, to: Sid, frame: Frame, proof: &str) -> Message {
    Message {
        from,
        to: Some(to),
        frame,
        title: "The member's proof".into(),
        explain: "The boss is real, so now the member proves who they are. Bound to this session, \
                  and to the role of member."
            .into(),
        inside: Some(open_proof(proof)),
    }
}

pub fn ready(from: Sid, to: Sid, frame: Frame) -> Message {
    Message {
        from,
        to: Some(to),
        frame,
        title: "Ready: you are in".into(),
        explain: "The handshake is done.".into(),
        inside: Some(json!({ "type": "ready" })),
    }
}

pub fn text(from: Sid, to: Sid, frame: Frame, text: &str) -> Message {
    Message {
        from,
        to: Some(to),
        frame,
        title: "An encrypted text".into(),
        explain: "The boss encrypts a text for every member separately. The relay sees who sends \
                  something to whom, and roughly how long it is."
            .into(),
        inside: Some(json!({ "type": "text", "text": text })),
    }
}

pub fn goodbye(from: Sid, to: Sid, frame: Frame, why: String) -> Message {
    Message {
        from,
        to: Some(to),
        frame,
        title: "Goodbye".into(),
        explain: "Tells the other side that this session is over, so that nobody keeps waiting."
            .into(),
        inside: Some(json!({ "type": "goodbye", "why": why })),
    }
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
        "payload, as signed by CCP": read(payload),
        "GQ proof, instead of CCP's signature": format!("{} ({} characters)", short(gq), gq.len()),
    })
}
