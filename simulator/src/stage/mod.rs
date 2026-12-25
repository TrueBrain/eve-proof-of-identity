//! One relay with the apps that are connected to it. It runs the real protocol code, and writes
//! down everything that happens.

pub mod message;
mod narrator;

pub use message::Message;
pub use narrator::what_is_wrong;

use crate::{
    dice::Dice,
    protections::WeakenedProofs,
    stand_ins::relay::Relay,
    story::{lane_of, short, Story, Tone, RELAY},
};
use eve_proof_of_identity::{
    encoding::b64,
    handshake::{Boss, Context, Event, Member},
    identity::{Character, CharacterId},
    messages::{Frame, FromRelay, Sid, ToRelay},
    room::Room,
};
use serde_json::json;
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

#[derive(Default)]
pub struct Stage {
    pub story: Story,
    /// Seconds since 1970.
    pub now: u64,
    pub clients: BTreeMap<Sid, Client>,
    /// Who the boss would not let in, if the fleet check was not switched off.
    pub outsiders: BTreeSet<CharacterId>,
    pub dice: Dice,
    relay: Relay,
    /// Whose connection is this? Only we know that, the relay does not.
    lanes: BTreeMap<Sid, String>,
}

impl Stage {
    pub fn new(now: u64, dice: Dice) -> Stage {
        Stage { now, relay: Relay::new(dice.clone()), dice, ..Stage::default() }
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
        self.clients.insert(sid.clone(), Client { character: who.clone(), app, proofs });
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
        let mut ctx = Context { proofs: &proofs, now: self.now, rng: &mut self.dice };
        let (member, frame) = Member::new(room, sid.clone(), &mut ctx);
        let app = App::Member(member);
        self.clients.insert(sid.clone(), Client { character: who.clone(), app, proofs });
        (sid.clone(), message::hello(sid, frame))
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
            let send = ToRelay::Send { to: message.to.clone(), frame: message.frame.clone() };
            let deliveries = self.relay.receive(&message.from, send);
            let lanes = deliveries.iter().map(|(sid, _)| self.lanes[sid].clone()).collect();
            self.show(&message, lanes);
            for (receiver, _) in deliveries {
                queue.extend(self.deliver(&receiver, &message.from, &message.frame));
            }
        }
    }

    /// Write down that a message went to these lanes. Does not deliver it.
    pub fn show(&mut self, message: &Message, to: Vec<String>) {
        let from = self.lanes[&message.from].clone();
        let step = self.story.step(&from, Tone::Neutral, &message.title, &message.explain);
        step.to = to;
        step.fact("connection", short(&message.from));
        step.inside = message.inside.clone();
        step.wire =
            Some(json!(ToRelay::Send { to: message.to.clone(), frame: message.frame.clone() }));
    }

    /// Hand a frame to an app. Returns what the app wants to send in response.
    pub fn deliver(&mut self, to: &Sid, from: &Sid, frame: &Frame) -> Vec<Message> {
        let Some(client) = self.clients.get_mut(to) else {
            return vec![];
        };
        let mut ctx = Context { proofs: &client.proofs, now: self.now, rng: &mut self.dice };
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
        frames.map(|(to, frame)| message::text(sid.clone(), to, frame, text)).collect()
    }
}

fn join(room: &Room) -> ToRelay {
    ToRelay::Join { room: b64(room.id) }
}
