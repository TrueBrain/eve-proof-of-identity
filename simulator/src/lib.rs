//! Plays the eve-gq protocol in one process. Nothing in here is part of the protocol.
//!
//! * Stand-ins for what is out there: [`fake_sso`], [`esi`], [`relay`]
//! * Who takes part: [`cast`]
//! * The switches to weaken the protocol with: [`settings`]
//! * A relay with connected apps, running the real protocol: [`stage`]
//! * What happened, for on the screen: [`story`]
//! * The fleet you play with: [`simulation`]
//! * The attackers: [`attacks`]

pub mod attacks;
pub mod cast;
pub mod esi;
pub mod fake_sso;
pub mod fake_sso_keys;
pub mod relay;
pub mod settings;
pub mod simulation;
pub mod stage;
pub mod story;
#[cfg(target_arch = "wasm32")]
mod wasm;
