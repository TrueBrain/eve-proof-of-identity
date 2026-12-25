//! The relay. It passes on frames between connections in the same room, and that is all it does.
//!
//! A real one would be a WebSocket server around this same code, with rate limits.

use eve_gq_protocol::{
    encoding::b64,
    wire::{FromRelay, Sid, ToRelay},
};
use rand_core::{OsRng, RngCore};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Relay {
    /// Every connection, and the room it is in.
    connections: BTreeMap<Sid, Option<String>>,
}

impl Relay {
    /// Someone connects. They get a random name, so nobody can take someone else's.
    pub fn connect(&mut self) -> FromRelay {
        let mut random = [0; 9];
        OsRng.fill_bytes(&mut random);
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
                let deliver = FromRelay::Deliver {
                    from: from.clone(),
                    frame,
                };
                receivers
                    .into_iter()
                    .map(|sid| (sid, deliver.clone()))
                    .collect()
            }
        }
    }

    pub fn disconnect(&mut self, sid: &Sid) -> Vec<(Sid, FromRelay)> {
        let others = self.others_in_room(sid);
        self.connections.remove(sid);
        let gone = FromRelay::Gone { sid: sid.clone() };
        others
            .into_iter()
            .map(|other| (other, gone.clone()))
            .collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    use eve_gq_protocol::wire::Frame;

    fn join(relay: &mut Relay, room: &str) -> Sid {
        let FromRelay::Welcome { sid } = relay.connect() else {
            panic!("expected a welcome");
        };
        relay.receive(&sid, ToRelay::Join { room: room.into() });
        sid
    }

    fn send(relay: &mut Relay, from: &Sid, to: Option<&Sid>) -> Vec<Sid> {
        let frame = Frame::Sealed { sealed: vec![1] };
        let deliveries = relay.receive(
            from,
            ToRelay::Send {
                to: to.cloned(),
                frame,
            },
        );
        deliveries.into_iter().map(|(sid, _)| sid).collect()
    }

    #[test]
    fn frames_stay_in_the_room_and_go_to_the_right_connection() {
        let mut relay = Relay::default();
        let (a, b, c) = (
            join(&mut relay, "1"),
            join(&mut relay, "1"),
            join(&mut relay, "1"),
        );
        let elsewhere = join(&mut relay, "2");

        assert_eq!(send(&mut relay, &a, Some(&b)), std::slice::from_ref(&b));
        assert_eq!(send(&mut relay, &a, None).len(), 2);
        assert!(send(&mut relay, &a, Some(&elsewhere)).is_empty());
        assert!(send(&mut relay, &elsewhere, None).is_empty());

        assert_eq!(relay.disconnect(&c).len(), 2);
        assert_eq!(send(&mut relay, &a, None), [b]);
    }
}
