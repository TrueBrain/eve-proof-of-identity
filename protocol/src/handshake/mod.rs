//! Who does what, and when? The boss and the member, from the first hello to the last goodbye.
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
//!   | <---------------- [goodbye] ---------------> |
//! ```
//!
//! The boss goes first, so that members only reveal themselves to the real boss.
//!
//! [`Member`] is the left side, [`Boss`] the right side. Both are plain state machines: you feed them
//! the frames that arrive, and act on the [`Event`]s they return. They never touch the network, the
//! clock or the system's randomness themselves.
//!
//! # Keep asking ESI
//!
//! A proof says who someone is, not that they are still in the fleet, or still the boss. So keep
//! asking ESI, also after the handshake, and pass on every answer:
//!
//! * Which fleet are we in, and who is the boss? Everyone asks this. See [`Member::esi_says`] and
//!   [`Boss::esi_says`].
//! * Who are the members? Only the boss can ask this. See [`Boss::set_members`].
//!
//! Nothing changes as long as ESI does not answer. How long to trust its last answer is up to the
//! app: it can always stop by disconnecting.

mod boss;
mod event;
mod member;

pub use boss::Boss;
pub use event::{Context, Event};
pub use member::Member;

/// How long the other side may take to answer, in seconds.
pub const HANDSHAKE_TIMEOUT: u64 = 30;

/// How long ESI may take to list someone who just joined, in seconds.
pub const PENDING_TIMEOUT: u64 = 90;
