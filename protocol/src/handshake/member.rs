//! The member's side of the handshake. See [`super`] for a picture of it.

use super::{Context, Event, HANDSHAKE_TIMEOUT, PENDING_TIMEOUT};
use crate::{
    encryption::{
        channel::Channel,
        pake::{starting_point, KeyShare},
        session::{establish, Ends},
    },
    identity::{Character, CharacterId, Expected, Role},
    messages::{Frame, Inner, Sid},
    room::Room,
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

/// The boss, once we know that it is really them.
struct Peer {
    sid: Sid,
    character: Character,
    channel: Channel,
}

// What the app calls.
impl Member {
    /// Start a handshake. Send the returned frame to everyone in the room.
    ///
    /// Use a new connection to the relay, and so a new `my_sid`, for every attempt.
    pub fn new(room: Room, my_sid: Sid, ctx: &mut Context) -> (Member, Frame) {
        let start = starting_point(&room.secret, &room.id, my_sid.as_bytes());
        let share = KeyShare::new(&start, ctx.rng);
        let state = State::WaitingForBoss { since: ctx.now };
        let member = Member { room, my_sid, share, state };
        let hello = member.hello();
        (member, hello)
    }

    /// The hello once more, or `None` if the boss has already answered.
    ///
    /// Send this every few seconds: the boss may not have been in the room yet the first time. The
    /// boss ignores hellos it has already seen.
    pub fn hello_again(&self) -> Option<Frame> {
        matches!(self.state, State::WaitingForBoss { .. }).then(|| self.hello())
    }

    /// A frame arrived.
    pub fn receive(&mut self, from: &Sid, frame: &Frame, ctx: &mut Context) -> Vec<Event> {
        // Take the state out. Every branch puts one back, or leaves us closed.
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
        match &mut self.state {
            State::Open { boss } => Some(boss.send(&Inner::Text { text: text.into() })),
            _ => None,
        }
    }

    /// ESI told us again which fleet we are in, and who its boss is; `None` if we are in no fleet.
    ///
    /// If that changed, this is over: who the boss is, is part of the keys. Without this, someone who
    /// is no longer the boss could go on giving orders.
    pub fn esi_says(&mut self, fleet: Option<(u64, CharacterId)>) -> Vec<Event> {
        let Some(why) = self.room.what_changed(fleet) else {
            return vec![];
        };
        match std::mem::replace(&mut self.state, State::Closed) {
            State::WaitingForBoss { .. } => vec![Event::GaveUp { why: why.into() }],
            State::WaitingForReady { boss, .. } | State::Open { boss } => self.close(boss, why),
            State::Closed => vec![],
        }
    }

    /// Call this every few seconds, to give up if the boss takes too long.
    pub fn tick(&mut self, now: u64) -> Vec<Event> {
        let deadline = match self.state {
            State::WaitingForBoss { since } => since + HANDSHAKE_TIMEOUT,
            // The boss may keep us waiting until ESI lists us in the fleet.
            State::WaitingForReady { since, .. } => since + HANDSHAKE_TIMEOUT + PENDING_TIMEOUT,
            State::Open { .. } | State::Closed => return vec![],
        };
        if now < deadline {
            return vec![];
        }
        self.state = State::Closed;
        vec![Event::GaveUp { why: "the boss did not answer in time".into() }]
    }

    /// The relay says that this connection is gone.
    pub fn gone(&mut self, sid: &Sid) -> Vec<Event> {
        match &self.state {
            State::WaitingForReady { boss, .. } | State::Open { boss } if boss.sid == *sid => {
                self.state = State::Closed;
                vec![Event::closed(sid, "the boss disconnected")]
            }
            _ => vec![],
        }
    }

    /// The boss, once the handshake is done.
    pub fn boss(&self) -> Option<&Character> {
        match &self.state {
            State::Open { boss } => Some(&boss.character),
            _ => None,
        }
    }

    /// Is this over? If we are still in the fleet: reconnect to try again.
    pub fn is_closed(&self) -> bool {
        matches!(self.state, State::Closed)
    }
}

// The steps of the handshake.
impl Member {
    fn hello(&self) -> Frame {
        Frame::Hello { share: self.share.public.to_vec() }
    }

    fn on_reply(
        &mut self,
        from: &Sid,
        share: &[u8],
        sealed: &[u8],
        ctx: &mut Context,
    ) -> Vec<Event> {
        // Do they know who our boss is? If not, the keys differ and we cannot decrypt it.
        let ends = Ends { member: &self.my_sid, boss: from };
        let established = establish(&self.room, Role::Member, &self.share, share, ends);
        let Some((session, mut channel)) = established else {
            return vec![Event::ignored(from, "malformed key share")];
        };
        let Ok(Inner::Proof { proof }) = channel.open(sealed) else {
            let why = "cannot decrypt it: they do not know who our boss is";
            return vec![Event::ignored(from, why)];
        };
        let mut events = vec![Event::KeysAgreed { peer: from.clone(), session }];

        // Are they our boss?
        let expected = Expected { session, role: Role::Boss, character: Some(self.room.boss) };
        let report = ctx.proofs.verify(&proof, &expected, ctx.now);
        let accepted = report.accepted().cloned();
        events.push(Event::ProofChecked { peer: from.clone(), report });
        let Some(character) = accepted else {
            events.push(Event::ignored(from, "this is not our boss"));
            return events;
        };

        // They are. Now it is our turn to prove who we are.
        let mut boss = Peer { sid: from.clone(), character, channel };
        match ctx.proofs.prove(&session, Role::Member, ctx.rng) {
            Ok(proof) => {
                events.push(boss.send(&Inner::Proof { proof }));
                self.state = State::WaitingForReady { boss, since: ctx.now };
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
            Ok(Inner::Goodbye { why }) => vec![Event::closed(&boss.sid, &why)],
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
            Ok(Inner::Goodbye { why }) => vec![Event::closed(&boss.sid, &why)],
            _ => self.close(boss, "a message was repeated, skipped or changed"),
        }
    }

    /// End the session, and tell the boss.
    fn close(&mut self, mut boss: Peer, why: &str) -> Vec<Event> {
        self.state = State::Closed;
        let goodbye = boss.send(&Inner::Goodbye { why: why.into() });
        vec![Event::closed(&boss.sid, why), goodbye]
    }
}

impl Peer {
    fn send(&mut self, inner: &Inner) -> Event {
        let sealed = self.channel.seal(inner);
        Event::Send { to: self.sid.clone(), frame: Frame::Sealed { sealed } }
    }
}
