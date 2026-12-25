//! The switches to weaken the protocol with, to see what each part of it is for.
//!
//! The protocol itself has no such switches, and should not: an attacker would try to talk clients
//! into using them. Everything here works from the outside.

use eve_gq_protocol::{
    proof::{CharacterId, Check, Expected, GqProofs, ProofSystem, Report, Role, SessionId},
    room::Room,
};
use rand_core::CryptoRngCore;
use serde::Deserialize;
use std::{cell::RefCell, collections::BTreeSet};

#[derive(Clone, Debug, Deserialize)]
pub struct Settings {
    /// Hide who the boss is from the relay.
    pub pake: bool,
    /// The boss only lets in characters that are in the fleet.
    pub check_fleet: bool,
    /// These checks of the identity proof are ignored.
    pub skip: BTreeSet<Check>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            pake: true,
            check_fleet: true,
            skip: BTreeSet::new(),
        }
    }
}

impl Settings {
    /// Without PAKE, everybody uses the same well-known "secret". That makes it an ordinary key
    /// exchange: all start from the same point, and an attacker can too.
    pub fn room(&self, fleet_id: u64, boss: CharacterId) -> Room {
        let mut room = Room::new(fleet_id, boss);
        if !self.pake {
            room.secret = vec![];
        }
        room
    }
}

/// GQ proofs, with some of the checks ignored.
pub struct WeakenedProofs {
    pub inner: GqProofs,
    pub skip: BTreeSet<Check>,
    /// How far the simulated clock is ahead of the real one, in seconds. Real tokens know nothing of
    /// "wait 90 seconds", so they are checked against the real time.
    pub clock_ahead: u64,
    /// The last proof we made, to show it on the screen. On the wire it is encrypted.
    pub last_made: RefCell<String>,
}

impl WeakenedProofs {
    pub fn new(inner: GqProofs, settings: &Settings) -> WeakenedProofs {
        WeakenedProofs {
            inner,
            skip: settings.skip.clone(),
            clock_ahead: 0,
            last_made: RefCell::default(),
        }
    }
}

impl ProofSystem for WeakenedProofs {
    fn prove(
        &self,
        session: &SessionId,
        role: Role,
        rng: &mut dyn CryptoRngCore,
    ) -> Result<String, String> {
        let proof = self.inner.prove(session, role, rng)?;
        self.last_made.replace(proof.clone());
        Ok(proof)
    }

    fn verify(&self, proof: &str, expected: &Expected, now: u64) -> Report {
        let mut report = self.inner.verify(proof, expected, now - self.clock_ahead);
        for line in &mut report.checks {
            if !line.passed && self.skip.contains(&line.check) {
                line.passed = true;
                line.detail = format!("SWITCHED OFF, would have failed: {}", line.detail);
            }
        }
        report
    }
}
