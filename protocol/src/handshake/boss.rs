//! The boss's side of the handshake. See [`super`] for a picture of it.
//!
//! The boss has a separate session with every member.

use super::{Context, Event, HANDSHAKE_TIMEOUT, PENDING_TIMEOUT};
use crate::{
    encryption::{
        channel::Channel,
        pake::{starting_point, KeyShare},
        session::{establish, Ends},
    },
    identity::{Character, CharacterId, Expected, Role, SessionId},
    messages::{Frame, Inner, Sid},
    room::Room,
};
use std::collections::{BTreeMap, BTreeSet};

pub struct Boss {
    room: Room,
    my_sid: Sid,
    /// The fleet's members, according to ESI.
    members: BTreeSet<CharacterId>,
    sessions: BTreeMap<Sid, Session>,
    /// How many handshakes were not finished. Every wrong guess of who the boss is ends up in here, so
    /// if this keeps growing, someone is trying to find out. The app should warn the user.
    pub failed_handshakes: u32,
    /// We are no longer the boss of this fleet.
    is_over: bool,
}

/// A session with one member.
struct Session {
    sid: Sid,
    id: SessionId,
    channel: Channel,
    state: State,
}

enum State {
    /// We sent our proof, and wait for theirs.
    WaitingForProof {
        since: u64,
    },
    /// Proven, but not on the member list yet.
    Pending {
        character: Character,
        since: u64,
    },
    Open {
        character: Character,
    },
    /// Kept, so that this connection does not get a second try.
    Closed,
}

// What the app calls.
impl Boss {
    pub fn new(room: Room, my_sid: Sid, members: BTreeSet<CharacterId>) -> Boss {
        Boss {
            room,
            my_sid,
            members,
            sessions: BTreeMap::new(),
            failed_handshakes: 0,
            is_over: false,
        }
    }

    /// A frame arrived.
    pub fn receive(&mut self, from: &Sid, frame: &Frame, ctx: &mut Context) -> Vec<Event> {
        match frame {
            Frame::Hello { share } => self.on_hello(from, share, ctx),
            Frame::Sealed { sealed } => self.on_sealed(from, sealed, ctx),
            // Someone else who thinks they are the boss.
            Frame::Reply { .. } => vec![],
        }
    }

    /// ESI told us again which fleet we are in, and who its boss is; `None` if we are in no fleet.
    ///
    /// If we are no longer the boss, this closes every session, and does not answer anyone any more.
    /// This is only good manners: members have to find out for themselves, see
    /// [`super::Member::esi_says`].
    pub fn esi_says(&mut self, fleet: Option<(u64, CharacterId)>) -> Vec<Event> {
        let Some(why) = self.room.what_changed(fleet) else {
            return vec![];
        };
        self.is_over = true;
        let sessions = self.sessions.values_mut();
        let still_there = sessions.filter(|session| !matches!(session.state, State::Closed));
        still_there.flat_map(|session| session.close(why)).collect()
    }

    /// Are we no longer the boss? If we are still in the fleet: reconnect as a member.
    pub fn is_closed(&self) -> bool {
        self.is_over
    }

    /// ESI gave us a new member list: let in who was pending, cut off who left.
    pub fn set_members(&mut self, members: BTreeSet<CharacterId>) -> Vec<Event> {
        self.members = members;
        let mut events = vec![];
        for session in self.sessions.values_mut() {
            match &session.state {
                State::Pending { character, .. } if self.members.contains(&character.id) => {
                    let character = character.clone();
                    events.extend(session.open(character));
                }
                State::Open { character } if !self.members.contains(&character.id) => {
                    events.extend(session.close("left the fleet"));
                }
                _ => {}
            }
        }
        events
    }

    /// Send a text to every member: encrypted separately for each of them.
    pub fn say(&mut self, text: &str) -> Vec<Event> {
        let sessions = self.sessions.values_mut();
        let open = sessions.filter(|session| matches!(session.state, State::Open { .. }));
        open.map(|session| session.send(&Inner::Text { text: text.into() })).collect()
    }

    /// Call this every few seconds, to give up on those who take too long.
    pub fn tick(&mut self, now: u64) -> Vec<Event> {
        let mut events = vec![];
        for session in self.sessions.values_mut() {
            match session.state {
                State::WaitingForProof { since } if now >= since + HANDSHAKE_TIMEOUT => {
                    self.failed_handshakes += 1;
                    events.extend(session.close("no proof in time"));
                }
                State::Pending { since, .. } if now >= since + PENDING_TIMEOUT => {
                    events.extend(session.close("not in the fleet, according to ESI"));
                }
                _ => {}
            }
        }
        events
    }

    /// The relay says that this connection is gone.
    pub fn gone(&mut self, sid: &Sid) -> Vec<Event> {
        match self.sessions.remove(sid).map(|session| session.state) {
            None | Some(State::Closed) => return vec![],
            // They may have left because they could not read our reply: a wrong guess.
            Some(State::WaitingForProof { .. }) => self.failed_handshakes += 1,
            Some(_) => {}
        }
        vec![Event::closed(sid, "disconnected")]
    }

    /// Who we have a finished handshake with.
    pub fn connected(&self) -> impl Iterator<Item = &Character> {
        self.sessions.values().filter_map(|session| match &session.state {
            State::Open { character } => Some(character),
            _ => None,
        })
    }
}

// The steps of the handshake.
impl Boss {
    fn on_hello(&mut self, from: &Sid, share: &[u8], ctx: &mut Context) -> Vec<Event> {
        if self.is_over {
            return vec![];
        }
        // One handshake per connection. This also makes that one connection gets one guess.
        if self.sessions.contains_key(from) {
            return vec![];
        }

        // Agree on a key.
        let start = starting_point(&self.room.secret, &self.room.id, from.as_bytes());
        let mine = KeyShare::new(&start, ctx.rng);
        let ends = Ends { member: from, boss: &self.my_sid };
        let established = establish(&self.room, Role::Boss, &mine, share, ends);
        let Some((id, mut channel)) = established else {
            return vec![Event::ignored(from, "malformed key share")];
        };

        // Prove who we are, readable only for someone who already knows who the boss is.
        let proof = match ctx.proofs.prove(&id, Role::Boss, ctx.rng) {
            Ok(proof) => proof,
            Err(why) => {
                return vec![Event::ignored(from, &format!("cannot prove who we are: {why}"))]
            }
        };
        let sealed = channel.seal(&Inner::Proof { proof });
        let reply = Frame::Reply { share: mine.public.to_vec(), sealed };

        let state = State::WaitingForProof { since: ctx.now };
        self.sessions.insert(from.clone(), Session { sid: from.clone(), id, channel, state });
        vec![
            Event::KeysAgreed { peer: from.clone(), session: id },
            Event::Send { to: from.clone(), frame: reply },
        ]
    }

    fn on_sealed(&mut self, from: &Sid, sealed: &[u8], ctx: &mut Context) -> Vec<Event> {
        let Some(session) = self.sessions.get_mut(from) else {
            return vec![];
        };
        match session.state {
            State::Closed => vec![],
            State::WaitingForProof { .. } => match session.channel.open(sealed) {
                Ok(Inner::Proof { proof }) => self.on_proof(from, &proof, ctx),
                Ok(_) => self.fail(from, "expected a proof, got something else"),
                Err(_) => self.fail(from, "cannot decrypt it: they do not know who the boss is"),
            },
            State::Pending { .. } | State::Open { .. } => session.on_message(sealed),
        }
    }

    fn on_proof(&mut self, from: &Sid, proof: &str, ctx: &mut Context) -> Vec<Event> {
        let session = self.sessions.get_mut(from).expect("the caller just used it");

        // Who is it?
        let expected = Expected { session: session.id, role: Role::Member, character: None };
        let report = ctx.proofs.verify(proof, &expected, ctx.now);
        let accepted = report.accepted().cloned();
        let mut events = vec![Event::ProofChecked { peer: from.clone(), report }];

        // Are they in the fleet?
        events.extend(match accepted {
            None => self.fail(from, "the proof was not accepted"),
            Some(character) if self.members.contains(&character.id) => session.open(character),
            Some(character) => {
                session.state = State::Pending { character: character.clone(), since: ctx.now };
                vec![Event::Pending { peer: from.clone(), character }]
            }
        });
        events
    }

    /// Close a session before we know who it is.
    fn fail(&mut self, sid: &Sid, why: &str) -> Vec<Event> {
        self.failed_handshakes += 1;
        self.sessions.get_mut(sid).expect("the caller just used it").close(why)
    }
}

impl Session {
    /// The handshake is done: let them in.
    fn open(&mut self, character: Character) -> Vec<Event> {
        self.state = State::Open { character: character.clone() };
        let ready = self.send(&Inner::Ready);
        vec![Event::Open { peer: self.sid.clone(), character }, ready]
    }

    /// A message from someone who has proven who they are.
    fn on_message(&mut self, sealed: &[u8]) -> Vec<Event> {
        match (&self.state, self.channel.open(sealed)) {
            (State::Open { .. }, Ok(Inner::Text { text })) => {
                vec![Event::Text { peer: self.sid.clone(), text }]
            }
            (_, Ok(Inner::Goodbye { why })) => {
                self.state = State::Closed;
                vec![Event::closed(&self.sid, &format!("they said goodbye: {why}"))]
            }
            _ => self.close("a message was repeated, skipped or changed"),
        }
    }

    /// End the session, and tell the member, so that they can reconnect.
    fn close(&mut self, why: &str) -> Vec<Event> {
        self.state = State::Closed;
        let goodbye = self.send(&Inner::Goodbye { why: why.into() });
        vec![Event::closed(&self.sid, why), goodbye]
    }

    fn send(&mut self, inner: &Inner) -> Event {
        let sealed = self.channel.seal(inner);
        Event::Send { to: self.sid.clone(), frame: Frame::Sealed { sealed } }
    }
}
