//! Where an attack takes place: a boss, a member, an attacker, and the relay between them.

use crate::{
    cast::Cast,
    dice::Dice,
    protections::{Protections, WeakenedProofs},
    stage::{Message, Stage},
    story::{lane_of, LaneRole, ATTACKER, RELAY},
};
use eve_proof_of_identity::{
    identity::{Character, CharacterId, GqProofs},
    messages::Sid,
    room::Room,
};
use std::collections::BTreeSet;

/// What the boss tells the fleet. Not for the attacker's ears.
pub const SECRET_ORDER: &str = "Jump on contact";

pub struct Scene<'a> {
    pub cast: &'a Cast,
    pub protections: Protections,
    pub stage: Stage,
    pub fleet_id: u64,
    pub fleet: BTreeSet<CharacterId>,
    room: Room,
    pub boss: Character,
    /// The member under attack.
    pub member: Character,
    /// The attacker has the token of this character. If only two take part, this is the member.
    pub other: Character,
}

impl Scene<'_> {
    pub fn new(
        cast: &Cast,
        protections: Protections,
        now: u64,
        dice: Dice,
    ) -> Result<Scene<'_>, String> {
        let [boss, member, ..] = &cast.characters[..] else {
            return Err("this takes at least two characters".into());
        };
        let other = cast.characters.last().expect("there are at least two");
        let fleet_id = 1_000_000_000_000 + now;
        Ok(Scene {
            cast,
            room: protections.room(fleet_id, boss.id),
            protections,
            stage: Stage::new(now, dice),
            fleet_id,
            fleet: cast.everyone(),
            boss: boss.clone(),
            member: member.clone(),
            other: other.clone(),
        })
    }

    /// The relay itself is the attacker.
    pub fn evil_relay(&mut self) {
        self.lanes(RELAY, "Malicious relay");
    }

    /// The relay is honest, someone else is the attacker.
    pub fn outside_attacker(&mut self) {
        self.lanes(ATTACKER, "Attacker");
    }

    pub fn lanes(&mut self, attacker: &str, name: &str) {
        let relay_is_evil = attacker == RELAY;
        let story = &mut self.stage.story;
        story.lane(lane_of(self.boss.id), &self.boss.name, LaneRole::Boss);
        match relay_is_evil {
            true => story.lane(RELAY, name, LaneRole::Attacker),
            false => story.lane(RELAY, "Relay", LaneRole::Relay),
        }
        if attacker != lane_of(self.member.id) {
            story.lane(lane_of(self.member.id), &self.member.name, LaneRole::Member);
        }
        if !relay_is_evil {
            story.lane(attacker, name, LaneRole::Attacker);
        }
    }

    pub fn attacker_lane(&self) -> String {
        let mut lanes = self.stage.story.lanes.iter();
        let attacker = lanes.find(|lane| lane.role == LaneRole::Attacker);
        attacker.expect("every scene has an attacker").id.clone()
    }

    /// The room, for someone who knows the fleet and its boss.
    pub fn right_room(&self) -> Room {
        self.room.clone()
    }

    /// The app of this character, with its token.
    pub fn proofs(&self, id: CharacterId) -> GqProofs {
        self.cast.proofs(id, self.stage.now).expect("a character that takes part")
    }

    pub fn start_boss(&mut self) -> Sid {
        self.start_boss_with(|_| {})
    }

    /// `change` can alter the boss's app first.
    pub fn start_boss_with(&mut self, change: impl FnOnce(&mut GqProofs)) -> Sid {
        let mut proofs = self.proofs(self.boss.id);
        change(&mut proofs);
        let proofs = WeakenedProofs::new(proofs, &self.protections);
        let members = match self.protections.check_fleet {
            true => self.fleet.clone(),
            false => self.cast.everyone(),
        };
        self.stage.start_boss(&self.boss, self.right_room(), members, proofs)
    }

    /// Returns the hello, which the attacker can get hold of first.
    pub fn start_member(&mut self) -> (Sid, Message) {
        let proofs = WeakenedProofs::new(self.proofs(self.member.id), &self.protections);
        self.stage.start_member(&self.member, self.right_room(), proofs)
    }
}
