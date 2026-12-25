//! Plays the eve-gq protocol in one process. Nothing in here is part of the protocol.
//!
//! 1. [`stand_ins`]: replacements for what is out there: the relay, ESI and the EVE SSO
//! 2. [`cast`]: who takes part
//! 3. [`settings`]: the switches to weaken the protocol with
//! 4. [`stage`]: a relay with connected apps, running the real protocol
//! 5. [`story`]: what happened, for on the screen
//! 6. [`simulation`]: the fleet you play with
//! 7. [`attacks`]: "can I break this?"
//!
//! The web page talks to `wasm.rs`, which passes it on to the last two.

pub mod attacks;
pub mod cast;
pub mod settings;
pub mod simulation;
pub mod stage;
pub mod stand_ins;
pub mod story;
#[cfg(target_arch = "wasm32")]
mod wasm;
