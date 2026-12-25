//! A stand-in for ESI. It knows about one fleet.

use eve_gq_protocol::proof::CharacterId;
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub struct Esi {
    pub fleet_id: u64,
    pub boss: CharacterId,
    pub members: BTreeSet<CharacterId>,
}

impl Esi {
    /// `GET /characters/{id}/fleet`: the fleet's ID and its boss, if this character is in it.
    pub fn fleet_of(&self, character: CharacterId) -> Option<(u64, CharacterId)> {
        self.members
            .contains(&character)
            .then_some((self.fleet_id, self.boss))
    }

    /// `GET /fleets/{fleet_id}/members`: only works for the boss.
    pub fn fleet_members(&self, asked_by: CharacterId) -> Option<BTreeSet<CharacterId>> {
        (asked_by == self.boss).then(|| self.members.clone())
    }
}
