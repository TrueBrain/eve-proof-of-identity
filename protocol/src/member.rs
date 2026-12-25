//! The member's side of the handshake.
//!
//! ```text
//! member                                         boss
//!   | -- Hello: key share -----------------------> |
//!   | <- Reply: key share, [proof as boss] ------- |
//!   |    check it, or ignore this reply            |
//!   | -- [proof as member] ----------------------> |
//!   |                         check it, or close   |
//!   | <- [ready] --------------------------------- |
//!   | <----------------- [texts] ----------------> |        [...] = encrypted
//! ```
//!
//! The boss goes first, so that members only reveal themselves to the real boss.

use crate::{
    boss::{HANDSHAKE_TIMEOUT, PENDING_TIMEOUT},
    channel::Channel,
    event::{Context, Event},
    pake::{starting_point, KeyShare},
    proof::{Character, Expected, Role},
    room::Room,
    session::{establish, Ends},
    wire::{Frame, Inner, Sid},
};

pub struct Member {
    room: Room,
    my_sid: Sid,
    share: KeyShare,
    state: State,
}

enum State {
    /// We said hello. Anyone in the room can answer, so we wait until the real boss does.
    WaitingForBoss {
        since: u64,
    },
    /// The boss is real, and has our proof.
    WaitingForReady {
        boss: Peer,
        since: u64,
    },
    Open {
        boss: Peer,
    },
    Closed,
}

struct Peer {
    sid: Sid,
    character: Character,
    channel: Channel,
}

impl Member {
    /// Start a handshake. Send the returned frame to everyone in the room.
    ///
    /// Use a new connection to the relay, and so a new `my_sid`, for every attempt.
    pub fn new(room: Room, my_sid: Sid, ctx: &mut Context) -> (Member, Frame) {
        let start = starting_point(&room.secret, &room.id, my_sid.as_bytes());
        let share = KeyShare::new(&start, ctx.rng);
        let member = Member {
            room,
            my_sid,
            share,
            state: State::WaitingForBoss { since: ctx.now },
        };
        let hello = member.hello();
        (member, hello)
    }

    /// The hello once more, or `None` if the boss has already answered.
    ///
    /// Send this every few seconds: the boss may not have been in the room yet the first time. The
    /// boss ignores hellos it has already seen.
    pub fn hello_again(&self) -> Option<Frame> {
        match self.state {
            State::WaitingForBoss { .. } => Some(self.hello()),
            _ => None,
        }
    }

    fn hello(&self) -> Frame {
        Frame::Hello {
            share: self.share.public.to_vec(),
        }
    }

    /// The boss, once the handshake is done.
    pub fn boss(&self) -> Option<&Character> {
        match &self.state {
            State::Open { boss } => Some(&boss.character),
            _ => None,
        }
    }

    pub fn receive(&mut self, from: &Sid, frame: &Frame, ctx: &mut Context) -> Vec<Event> {
        match (std::mem::replace(&mut self.state, State::Closed), frame) {
            (state @ State::WaitingForBoss { .. }, Frame::Reply { share, sealed }) => {
                // Anyone in the room can send a reply. A bad one is ignored, and we keep waiting.
                // Otherwise a stranger could keep us from ever reaching the real boss.
                self.state = state;
                self.on_reply(from, share, sealed, ctx)
            }
            (State::WaitingForReady { boss, .. }, Frame::Sealed { sealed })
                if boss.sid == *from =>
            {
                self.on_ready(boss, sealed)
            }
            (State::Open { boss }, Frame::Sealed { sealed }) if boss.sid == *from => {
                self.on_text(boss, sealed)
            }
            // Not for us: other members saying hello, or someone who is not our boss.
            (state, _) => {
                self.state = state;
                vec![]
            }
        }
    }

    /// Encrypt a text for the boss. `None` if the handshake is not done.
    pub fn say(&mut self, text: &str) -> Option<Event> {
        let State::Open { boss } = &mut self.state else {
            return None;
        };
        Some(boss.send(&Inner::Text { text: text.into() }))
    }

    /// The relay says that this connection is gone.
    pub fn gone(&mut self, sid: &Sid) -> Vec<Event> {
        match &self.state {
            State::WaitingForReady { boss, .. } | State::Open { boss } if boss.sid == *sid => {
                self.state = State::Closed;
                vec![closed(sid, "the boss disconnected")]
            }
            _ => vec![],
        }
    }

    fn on_reply(
        &mut self,
        from: &Sid,
        share: &[u8],
        sealed: &[u8],
        ctx: &mut Context,
    ) -> Vec<Event> {
        let ends = Ends {
            member: &self.my_sid,
            boss: from,
        };
        let established = establish(&self.room, Role::Member, &self.share, share, ends);
        let Some((session, mut channel)) = established else {
            return ignored(from, "malformed key share");
        };
        let Ok(Inner::Proof { proof }) = channel.open(sealed) else {
            return ignored(from, "cannot decrypt it: they do not know who our boss is");
        };
        let keys_agreed = Event::KeysAgreed {
            peer: from.clone(),
            session,
        };

        let expected = Expected {
            session,
            role: Role::Boss,
            character: Some(self.room.boss),
        };
        let report = ctx.proofs.verify(&proof, &expected, ctx.now);
        let accepted = report.accepted().cloned();
        let checked = Event::ProofChecked {
            peer: from.clone(),
            report,
        };
        let mut events = vec![keys_agreed, checked];

        let Some(character) = accepted else {
            events.extend(ignored(from, "this is not our boss"));
            return events;
        };
        let mut boss = Peer {
            sid: from.clone(),
            character,
            channel,
        };
        match ctx.proofs.prove(&session, Role::Member, ctx.rng) {
            Ok(proof) => {
                events.push(boss.send(&Inner::Proof { proof }));
                self.state = State::WaitingForReady {
                    boss,
                    since: ctx.now,
                };
            }
            Err(why) => events.extend(self.close(boss, &format!("cannot prove who we are: {why}"))),
        }
        events
    }

    fn on_ready(&mut self, mut boss: Peer, sealed: &[u8]) -> Vec<Event> {
        match boss.channel.open(sealed) {
            Ok(Inner::Ready) => {
                let (peer, character) = (boss.sid.clone(), boss.character.clone());
                self.state = State::Open { boss };
                vec![Event::Open { peer, character }]
            }
            Ok(Inner::Goodbye { why }) => vec![closed(&boss.sid, &why)],
            _ => self.close(boss, "expected 'ready', got something else"),
        }
    }

    fn on_text(&mut self, mut boss: Peer, sealed: &[u8]) -> Vec<Event> {
        match boss.channel.open(sealed) {
            Ok(Inner::Text { text }) => {
                let peer = boss.sid.clone();
                self.state = State::Open { boss };
                vec![Event::Text { peer, text }]
            }
            Ok(Inner::Goodbye { why }) => vec![closed(&boss.sid, &why)],
            _ => self.close(boss, "a message was repeated, skipped or changed"),
        }
    }

    /// Call this every few seconds, to give up if the boss takes too long.
    pub fn tick(&mut self, now: u64) -> Vec<Event> {
        let too_long = match self.state {
            State::WaitingForBoss { since } => now >= since + HANDSHAKE_TIMEOUT,
            // The boss may keep us waiting until ESI lists us in the fleet.
            State::WaitingForReady { since, .. } => {
                now >= since + HANDSHAKE_TIMEOUT + PENDING_TIMEOUT
            }
            State::Open { .. } | State::Closed => false,
        };
        if !too_long {
            return vec![];
        }
        self.state = State::Closed;
        vec![Event::GaveUp {
            why: "the boss did not answer in time".into(),
        }]
    }

    /// Is this over? If we are still in the fleet: reconnect to try again.
    pub fn is_closed(&self) -> bool {
        matches!(self.state, State::Closed)
    }

    /// End the session, and tell the boss.
    fn close(&mut self, mut boss: Peer, why: &str) -> Vec<Event> {
        self.state = State::Closed;
        let goodbye = boss.send(&Inner::Goodbye { why: why.into() });
        vec![closed(&boss.sid, why), goodbye]
    }
}

impl Peer {
    fn send(&mut self, inner: &Inner) -> Event {
        let sealed = self.channel.seal(inner);
        Event::Send {
            to: self.sid.clone(),
            frame: Frame::Sealed { sealed },
        }
    }
}

fn closed(peer: &Sid, why: &str) -> Event {
    Event::Closed {
        peer: peer.clone(),
        why: why.into(),
    }
}

fn ignored(peer: &Sid, why: &str) -> Vec<Event> {
    vec![Event::Ignored {
        peer: peer.clone(),
        why: why.into(),
    }]
}
