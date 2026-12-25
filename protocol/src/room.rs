//! How the members of a fleet find each other on the relay, and what they know that it does not.

use crate::{encoding::lp, identity::CharacterId};
use argon2::{Algorithm, Argon2, Params, Version};

/// What a client derives from its own ESI call, `GET /characters/{id}/fleet`.
#[derive(Clone)]
pub struct Room {
    pub fleet_id: u64,
    /// Tells the relay who belongs together. Everyone in the fleet derives the same.
    ///
    /// Derived from the fleet ID with a slow hash. A relay can still find the fleet ID by trying them
    /// all: it takes longer, but it is not impossible.
    pub id: [u8; 32],
    /// Who is the boss, according to ESI.
    pub boss: CharacterId,
    /// What the fleet knows and the relay does not. See [`crate::encryption::pake`].
    pub secret: Vec<u8>,
}

impl Room {
    pub fn new(fleet_id: u64, boss: CharacterId) -> Room {
        Room { fleet_id, id: room_id(fleet_id), boss, secret: secret(fleet_id, boss) }
    }

    /// Hold this against a new answer of ESI: the fleet ID and its boss, or `None` if we are not in a
    /// fleet. Returns what changed, if this is no longer the right room.
    pub fn what_changed(&self, fleet: Option<(u64, CharacterId)>) -> Option<&'static str> {
        match fleet {
            Some((id, _)) if id != self.fleet_id => Some("we are in another fleet"),
            Some((_, boss)) if boss != self.boss => Some("the fleet has another boss"),
            Some(_) => None,
            None => Some("we left the fleet"),
        }
    }
}

fn room_id(fleet_id: u64) -> [u8; 32] {
    // 19 MiB of memory, 2 passes, 1 thread.
    let params = Params::new(19 * 1024, 2, 1, Some(32)).expect("valid parameters");
    let mut id = [0; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(
            fleet_id.to_string().as_bytes(),
            b"eve-proof-of-identity/1/room",
            &mut id,
        )
        .expect("valid lengths");
    id
}

fn secret(fleet_id: u64, boss: CharacterId) -> Vec<u8> {
    [fleet_id, boss].map(|number| lp(number.to_string().as_bytes())).concat()
}
