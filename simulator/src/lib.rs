//! Plays the eve-gq protocol in one process. Nothing in here is part of the protocol.
//!
//! * Stand-ins for what is out there: [`fake_sso`], [`esi`], [`relay`]
//! * Who takes part: [`cast`]
//! * The switches to weaken the protocol with: [`settings`]

pub mod cast;
pub mod esi;
pub mod fake_sso;
pub mod fake_sso_keys;
pub mod relay;
pub mod settings;
