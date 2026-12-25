//! The eve-gq protocol. Everything a real client needs, and nothing about the simulator.
//!
//! Reading order:
//!
//! 1. [`gq`]: prove you hold a signature without showing it
//! 2. [`proof`]: use that to prove which EVE character you are

pub mod encoding;
pub mod gq;
pub mod keys;
pub mod proof;
