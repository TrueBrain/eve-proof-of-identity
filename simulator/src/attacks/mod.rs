//! "Can I break this?" Every attack on the list, carried out for real.
//!
//! The boss and the member under attack run the normal protocol code. The attacker does the
//! handshake by hand, with the same building blocks but without any of the checks. An attack only
//! counts as successful if the attacker really got something: a text they should not be able to
//! read, or a place in the fleet under a false name.
//!
//! The attacks are in `stolen_proofs`, `wrong_tokens`, `wrong_people`, `tampering` and `fishing`.
//! They are carried out in a `Scene`, with the tools in `attacker`.

mod attacker;
mod fishing;
mod scene;
mod stolen_proofs;
mod tampering;
mod wrong_people;
mod wrong_tokens;

use crate::{
    cast::Cast,
    settings::Settings,
    story::{Story, Tone},
};
use attacker::edit;
use eve_gq_protocol::identity::Check;
use scene::{Scene, SECRET_ORDER};
use serde::Serialize;

/// What stops an attack.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "check")]
pub enum Guard {
    /// One of the checks of the identity proof.
    Check(Check),
    /// The boss compares the character with the fleet's member list.
    Fleet,
    /// Hiding who the boss is.
    Pake,
    /// The numbered messages. There is no way to switch this off: it is how the encryption works.
    Encryption,
    /// Nothing. A known limit.
    Nothing,
}

#[derive(Serialize)]
pub struct Attack {
    pub id: &'static str,
    pub title: &'static str,
    pub story: &'static str,
    pub guard: Guard,
    #[serde(skip)]
    run: fn(&mut Scene) -> Attempt,
}

/// What the attacker got, or what stopped them.
type Attempt = Result<String, String>;

pub const ATTACKS: &[Attack] = &[
    stolen_proofs::RELAY_IN_THE_MIDDLE,
    stolen_proofs::REPLAY_OLD_PROOF,
    stolen_proofs::SEND_PROOF_BACK,
    stolen_proofs::EDIT_SESSION,
    wrong_tokens::CHANGE_CHARACTER,
    wrong_tokens::TOKEN_FROM_ANOTHER_APP,
    wrong_tokens::EXPIRED_TOKEN,
    wrong_people::NOT_IN_FLEET,
    wrong_people::PRETEND_TO_BE_BOSS,
    tampering::REPEAT_MESSAGE,
    tampering::REORDER_MESSAGES,
    tampering::CHANGE_MESSAGE,
    wrong_tokens::FORGE_TOKEN,
    fishing::FISH_FOR_BOSS,
    fishing::GUESS_THE_BOSS,
];

#[derive(Serialize)]
pub struct Outcome {
    pub succeeded: bool,
    pub summary: String,
    pub story: Story,
    pub leaks: Vec<String>,
}

pub fn run(id: &str, cast: &Cast, settings: &Settings, now: u64) -> Result<Outcome, String> {
    let attack = ATTACKS.iter().find(|attack| attack.id == id).ok_or("no such attack")?;
    let mut scene = Scene::new(cast, settings.clone(), now)?;
    let attempt = (attack.run)(&mut scene);

    let (tone, title) = match &attempt {
        Ok(_) => (Tone::Evil, "The attack works"),
        Err(_) => (Tone::Good, "The attack fails"),
    };
    let summary = attempt.clone().unwrap_or_else(|stopped| stopped);
    scene.stage.story.step(&scene.attacker_lane(), tone, title, &summary);
    Ok(Outcome {
        succeeded: attempt.is_ok(),
        summary,
        leaks: scene.stage.story.leaks(cast),
        story: scene.stage.story,
    })
}
