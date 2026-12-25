//! The protections that an attack can be tried without, to see what each of them is for.
//!
//! The protocol itself has no such switches, and should not: an attacker would try to talk clients
//! into using them. Everything here works from the outside.

use eve_proof_of_identity::{
    identity::{CharacterId, Check, Expected, GqProofs, ProofSystem, Report, Role, SessionId},
    room::Room,
};
use rand_core::CryptoRngCore;
use std::{cell::RefCell, collections::BTreeSet};

#[derive(Clone, Debug)]
pub struct Protections {
    /// Hide who the boss is from the relay.
    pub pake: bool,
    /// The boss only lets in characters that are in the fleet.
    pub check_fleet: bool,
    /// Members ask ESI again who the boss is, also after the handshake.
    pub check_new_boss: bool,
    /// These checks of the identity proof are ignored.
    pub skip: BTreeSet<Check>,
}

impl Default for Protections {
    fn default() -> Protections {
        Protections { pake: true, check_fleet: true, check_new_boss: true, skip: BTreeSet::new() }
    }
}

impl Protections {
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

/// In front of the detail of a check that failed, but was ignored.
pub const IGNORED: &str = "Ignored: ";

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
    pub fn new(inner: GqProofs, protections: &Protections) -> WeakenedProofs {
        WeakenedProofs {
            inner,
            skip: protections.skip.clone(),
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
                line.detail = format!("{IGNORED}{}", line.detail);
            }
        }
        report
    }
}
