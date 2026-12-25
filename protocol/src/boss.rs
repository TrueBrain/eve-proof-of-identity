//! The boss's side of the handshake. See [`crate::member`] for a picture of it.
//!
//! The boss has a separate session with every member.

use crate::{
    channel::Channel,
    event::{Context, Event},
    pake::{starting_point, KeyShare},
    proof::{Character, CharacterId, Expected, Role, SessionId},
    room::Room,
    session::{establish, Ends},
    wire::{Frame, Inner, Sid},
};
use std::collections::{BTreeMap, BTreeSet};

/// How long a member may take to send their proof, in seconds.
pub const HANDSHAKE_TIMEOUT: u64 = 30;

/// How long ESI may take to list someone who just joined, in seconds.
pub const PENDING_TIMEOUT: u64 = 90;

pub struct Boss {
    room: Room,
    my_sid: Sid,
    /// The fleet's members, according to ESI.
    members: BTreeSet<CharacterId>,
    sessions: BTreeMap<Sid, Session>,
    /// How many handshakes were not finished. Every wrong guess of who the boss is ends up in here, so
    /// if this keeps growing, someone is trying to find out. The app should warn the user.
    pub failed_handshakes: u32,
}

struct Session {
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

impl Boss {
    pub fn new(room: Room, my_sid: Sid, members: BTreeSet<CharacterId>) -> Boss {
        Boss {
            room,
            my_sid,
            members,
            sessions: BTreeMap::new(),
            failed_handshakes: 0,
        }
    }

    pub fn receive(&mut self, from: &Sid, frame: &Frame, ctx: &mut Context) -> Vec<Event> {
        match frame {
            Frame::Hello { share } => self.on_hello(from, share, ctx),
            Frame::Sealed { sealed } => self.on_sealed(from, sealed, ctx),
            // Someone else who thinks they are the boss.
            Frame::Reply { .. } => vec![],
        }
    }

    fn on_hello(&mut self, from: &Sid, share: &[u8], ctx: &mut Context) -> Vec<Event> {
        // One handshake per connection. This also makes that one connection gets one guess.
        if self.sessions.contains_key(from) {
            return vec![];
        }
        let start = starting_point(&self.room.secret, &self.room.id, from.as_bytes());
        let mine = KeyShare::new(&start, ctx.rng);
        let ends = Ends {
            member: from,
            boss: &self.my_sid,
        };
        let Some((id, mut channel)) = establish(&self.room, Role::Boss, &mine, share, ends) else {
            return vec![Event::Ignored {
                peer: from.clone(),
                why: "malformed key share".into(),
            }];
        };
        let proof = match ctx.proofs.prove(&id, Role::Boss, ctx.rng) {
            Ok(proof) => proof,
            Err(why) => {
                let why = format!("cannot prove who we are: {why}");
                return vec![Event::Ignored {
                    peer: from.clone(),
                    why,
                }];
            }
        };
        let sealed = channel.seal(&Inner::Proof { proof });
        let state = State::WaitingForProof { since: ctx.now };
        self.sessions
            .insert(from.clone(), Session { id, channel, state });
        vec![
            Event::KeysAgreed {
                peer: from.clone(),
                session: id,
            },
            Event::Send {
                to: from.clone(),
                frame: Frame::Reply {
                    share: mine.public.to_vec(),
                    sealed,
                },
            },
        ]
    }

    fn on_sealed(&mut self, from: &Sid, sealed: &[u8], ctx: &mut Context) -> Vec<Event> {
        let Some(session) = self.sessions.get_mut(from) else {
            return vec![];
        };
        let inner = match session.state {
            State::Closed => return vec![],
            _ => session.channel.open(sealed),
        };
        match (&session.state, inner) {
            (State::WaitingForProof { .. }, Ok(Inner::Proof { proof })) => {
                let expected = Expected {
                    session: session.id,
                    role: Role::Member,
                    character: None,
                };
                let report = ctx.proofs.verify(&proof, &expected, ctx.now);
                let accepted = report.accepted().cloned();
                let mut events = vec![Event::ProofChecked {
                    peer: from.clone(),
                    report,
                }];
                events.extend(match accepted {
                    Some(character) => self.on_proven(from, character, ctx.now),
                    None => self.fail(from, "the proof was not accepted"),
                });
                events
            }
            (State::WaitingForProof { .. }, Err(_)) => {
                self.fail(from, "cannot decrypt it: they do not know who the boss is")
            }
            (State::WaitingForProof { .. }, Ok(_)) => {
                self.fail(from, "expected a proof, got something else")
            }
            (_, Ok(Inner::Goodbye { why })) => {
                session.state = State::Closed;
                vec![closed(from, &format!("they said goodbye: {why}"))]
            }
            (State::Open { .. }, Ok(Inner::Text { text })) => {
                vec![Event::Text {
                    peer: from.clone(),
                    text,
                }]
            }
            _ => close(from, session, "a message was repeated, skipped or changed"),
        }
    }

    /// We know who it is. Now: are they in the fleet?
    fn on_proven(&mut self, sid: &Sid, character: Character, now: u64) -> Vec<Event> {
        let session = self.sessions.get_mut(sid).expect("the caller just used it");
        if self.members.contains(&character.id) {
            return open(sid, session, character);
        }
        session.state = State::Pending {
            character: character.clone(),
            since: now,
        };
        vec![Event::Pending {
            peer: sid.clone(),
            character,
        }]
    }

    fn fail(&mut self, sid: &Sid, why: &str) -> Vec<Event> {
        self.failed_handshakes += 1;
        let session = self.sessions.get_mut(sid).expect("the caller just used it");
        close(sid, session, why)
    }

    /// ESI gave us a new member list: let in who was pending, cut off who left.
    pub fn set_members(&mut self, members: BTreeSet<CharacterId>) -> Vec<Event> {
        self.members = members;
        let mut events = vec![];
        for (sid, session) in &mut self.sessions {
            match &session.state {
                State::Pending { character, .. } if self.members.contains(&character.id) => {
                    let character = character.clone();
                    events.extend(open(sid, session, character));
                }
                State::Open { character } if !self.members.contains(&character.id) => {
                    events.extend(close(sid, session, "left the fleet"));
                }
                _ => {}
            }
        }
        events
    }

    /// Call this every few seconds, to give up on those who take too long.
    pub fn tick(&mut self, now: u64) -> Vec<Event> {
        let mut events = vec![];
        for (sid, session) in &mut self.sessions {
            match session.state {
                State::WaitingForProof { since } if now >= since + HANDSHAKE_TIMEOUT => {
                    self.failed_handshakes += 1;
                    events.extend(close(sid, session, "no proof in time"));
                }
                State::Pending { since, .. } if now >= since + PENDING_TIMEOUT => {
                    events.extend(close(sid, session, "not in the fleet, according to ESI"));
                }
                _ => {}
            }
        }
        events
    }

    /// Send a text to every member: encrypted separately for each of them.
    pub fn say(&mut self, text: &str) -> Vec<Event> {
        let mut events = vec![];
        for (sid, session) in &mut self.sessions {
            if let State::Open { .. } = session.state {
                events.push(send(sid, session, &Inner::Text { text: text.into() }));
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
        vec![closed(sid, "disconnected")]
    }

    /// Who we have a finished handshake with.
    pub fn connected(&self) -> impl Iterator<Item = &Character> {
        self.sessions
            .values()
            .filter_map(|session| match &session.state {
                State::Open { character } => Some(character),
                _ => None,
            })
    }
}

fn open(sid: &Sid, session: &mut Session, character: Character) -> Vec<Event> {
    session.state = State::Open {
        character: character.clone(),
    };
    let ready = send(sid, session, &Inner::Ready);
    vec![
        Event::Open {
            peer: sid.clone(),
            character,
        },
        ready,
    ]
}

/// End a session, and tell the member, so that they can reconnect.
fn close(sid: &Sid, session: &mut Session, why: &str) -> Vec<Event> {
    session.state = State::Closed;
    let goodbye = send(sid, session, &Inner::Goodbye { why: why.into() });
    vec![closed(sid, why), goodbye]
}

fn closed(sid: &Sid, why: &str) -> Event {
    Event::Closed {
        peer: sid.clone(),
        why: why.into(),
    }
}

fn send(sid: &Sid, session: &mut Session, inner: &Inner) -> Event {
    let sealed = session.channel.seal(inner);
    Event::Send {
        to: sid.clone(),
        frame: Frame::Sealed { sealed },
    }
}
