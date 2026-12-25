//! The eve-gq protocol. Everything a real client needs, and nothing about the simulator.
//!
//! Reading order:
//!
//! 1. [`gq`]: prove you hold a signature without showing it
//! 2. [`proof`]: use that to prove which EVE character you are
//! 3. [`pake`]: agree on a secret key, without revealing who the boss is
//! 4. [`channel`]: encrypt messages with that key
//! 5. [`room`]: find each other on the relay
//! 6. [`member`]: the member's side of the handshake
//! 7. [`boss`]: the boss's side of the handshake

pub mod boss;
pub mod channel;
pub mod encoding;
pub mod event;
pub mod gq;
pub mod keys;
pub mod member;
pub mod pake;
pub mod proof;
pub mod room;
pub mod session;
pub mod wire;
