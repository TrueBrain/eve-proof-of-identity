//! Who are you? Proving that you are a certain EVE character, without a chance to pass it on.
//!
//! This file has all that the rest of the protocol knows about it. How it works:
//!
//! 1. [`token`]: what the EVE SSO signs when you log in
//! 2. [`proof`]: that token, with a proof in place of the signature
//! 3. [`gq`]: the maths of that proof
//! 4. [`report`]: everything that is checked, and what came out
//! 5. [`sso_keys`]: the keys that the EVE SSO signs with
//!
//! If the EVE SSO stops using RSA, GQ no longer works, and [`GqProofs`] has to be replaced by
//! another [`ProofSystem`]. Nothing outside of this folder has to change for that.

pub mod gq;
pub mod proof;
pub mod report;
pub mod sso_keys;
pub mod token;

pub use proof::GqProofs;
pub use report::{Check, CheckResult, Report};

use rand_core::CryptoRngCore;
use serde::{Deserialize, Serialize};

pub type CharacterId = u64;

#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct Character {
    pub id: CharacterId,
    pub name: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Boss,
    Member,
}

/// The fingerprint of one session between one boss and one member. See [`crate::encryption::session`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SessionId(pub [u8; 32]);

/// Makes and checks identity proofs.
pub trait ProofSystem {
    /// Prove who we are, in this session and this role.
    fn prove(
        &self,
        session: &SessionId,
        role: Role,
        rng: &mut dyn CryptoRngCore,
    ) -> Result<String, String>;

    /// Check a proof from the other side. `now` is in seconds since 1970.
    fn verify(&self, proof: &str, expected: &Expected, now: u64) -> Report;
}

/// What a proof has to be about, to be of any use to us.
#[derive(Clone, Copy)]
pub struct Expected {
    pub session: SessionId,
    pub role: Role,
    /// The member knows which character is the boss, so nobody else will do.
    /// The boss leaves this empty: it compares the outcome with the fleet's member list.
    pub character: Option<CharacterId>,
}
