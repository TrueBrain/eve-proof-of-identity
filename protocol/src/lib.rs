//! The eve-gq protocol. Everything a real client needs, and nothing about the simulator.
//!
//! It answers these questions, one after the other. This is also a good order to read it in:
//!
//! 1. [`room`]: how do we find each other?
//! 2. [`identity`]: who are you? Proving which EVE character you are
//! 3. [`encryption`]: how do we talk without anyone listening in, or changing what we say?
//! 4. [`handshake`]: who does what, and when? This puts the others together
//!
//! In a hurry? Start with [`handshake`]: [`handshake::Member`] and [`handshake::Boss`] are all that an
//! app has to use.
//!
//! [`messages`] lists everything that goes over the wire, [`encoding`] has a few helpers.

pub mod encoding;
pub mod encryption;
pub mod handshake;
pub mod identity;
pub mod messages;
pub mod room;
