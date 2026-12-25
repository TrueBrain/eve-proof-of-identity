//! What goes into, and comes out of, [`super::Member`] and [`super::Boss`].

use crate::{
    identity::{Character, ProofSystem, Report, SessionId},
    messages::{Frame, Sid},
};
use rand_core::CryptoRngCore;

/// What the state machines need from the outside world.
pub struct Context<'a> {
    pub proofs: &'a dyn ProofSystem,
    /// Seconds since 1970.
    pub now: u64,
    pub rng: &'a mut dyn CryptoRngCore,
}

#[derive(Debug)]
pub enum Event {
    /// Please hand this to the relay.
    Send { to: Sid, frame: Frame },
    /// We calculated the keys for a session with this peer. They only match if the peer knows who the
    /// boss is too, and that says nothing yet about who they are.
    KeysAgreed { peer: Sid, session: SessionId },
    /// We checked the peer's proof. If it was not accepted, a `Closed` or `Ignored` follows.
    ProofChecked { peer: Sid, report: Report },
    /// The boss only: the proof is fine, but ESI does not list this character in the fleet (yet).
    Pending { peer: Sid, character: Character },
    /// The handshake is done. From here on, texts can be sent both ways.
    Open { peer: Sid, character: Character },
    /// The peer sent us a text.
    Text { peer: Sid, text: String },
    /// Something arrived that is no good, but it does not affect our own session.
    Ignored { peer: Sid, why: String },
    /// This session is over. The member has to reconnect to try again.
    Closed { peer: Sid, why: String },
    /// The member only: the boss did not answer, or is no longer the boss. Reconnect to try again.
    GaveUp { why: String },
}

impl Event {
    pub(super) fn ignored(peer: &Sid, why: &str) -> Event {
        Event::Ignored { peer: peer.clone(), why: why.into() }
    }

    pub(super) fn closed(peer: &Sid, why: &str) -> Event {
        Event::Closed { peer: peer.clone(), why: why.into() }
    }
}
