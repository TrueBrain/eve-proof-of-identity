//! How do we talk without anyone listening in, or changing what we say?
//!
//! 1. [`pake`]: agree on a secret key, without revealing who the boss is
//! 2. [`session`]: turn that into the fingerprint and the keys of this one session
//! 3. [`channel`]: encrypt messages with those keys

pub mod channel;
pub mod pake;
pub mod session;
