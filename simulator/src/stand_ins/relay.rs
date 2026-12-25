//! The relay. It passes on frames between connections in the same room, and that is all it does.
//!
//! A real one would be a WebSocket server around this same code, with rate limits.

use crate::dice::Dice;
use eve_proof_of_identity::{
    encoding::b64,
    messages::{FromRelay, Sid, ToRelay},
};
use rand_core::RngCore;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Relay {
    /// Every connection, and the room it is in.
    connections: BTreeMap<Sid, Option<String>>,
    dice: Dice,
}

impl Relay {
    pub fn new(dice: Dice) -> Relay {
        Relay { dice, ..Relay::default() }
    }

    /// Someone connects. They get a random name, so nobody can take someone else's.
    pub fn connect(&mut self) -> FromRelay {
        let mut random = [0; 9];
        self.dice.fill_bytes(&mut random);
        let sid = b64(random);
        self.connections.insert(sid.clone(), None);
        FromRelay::Welcome { sid }
    }

    /// Handle a message. Returns what to deliver, and to whom.
    pub fn receive(&mut self, from: &Sid, message: ToRelay) -> Vec<(Sid, FromRelay)> {
        match message {
            ToRelay::Join { room } => {
                self.connections.insert(from.clone(), Some(room));
                vec![]
            }
            ToRelay::Send { to, frame } => {
                let mut receivers = self.others_in_room(from);
                if let Some(to) = to {
                    receivers.retain(|sid| *sid == to);
                }
                let deliver = FromRelay::Deliver { from: from.clone(), frame };
                receivers.into_iter().map(|sid| (sid, deliver.clone())).collect()
            }
        }
    }

    pub fn disconnect(&mut self, sid: &Sid) -> Vec<(Sid, FromRelay)> {
        let others = self.others_in_room(sid);
        self.connections.remove(sid);
        let gone = FromRelay::Gone { sid: sid.clone() };
        others.into_iter().map(|other| (other, gone.clone())).collect()
    }

    fn others_in_room(&self, sid: &Sid) -> Vec<Sid> {
        let Some(Some(room)) = self.connections.get(sid) else {
            return vec![];
        };
        let others = self.connections.iter();
        let others =
            others.filter(|(other, theirs)| *other != sid && theirs.as_ref() == Some(room));
        others.map(|(other, _)| other.clone()).collect()
    }
}
