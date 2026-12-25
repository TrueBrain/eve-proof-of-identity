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
    dice::Dice,
    protections::Protections,
    story::{Step, Story, Tone},
};
use attacker::edit;
use eve_proof_of_identity::identity::Check;
use rand_core::{OsRng, RngCore};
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
    /// Members keep asking ESI who the boss is.
    NewBoss,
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
    /// What the attacker does.
    pub story: &'static str,
    pub guard: Guard,
    /// How the guard stops it.
    pub protection: &'static str,
    #[serde(skip)]
    run: fn(&mut Scene) -> Attempt,
}

/// Attacks with the same goal.
#[derive(Serialize)]
pub struct Group {
    pub title: &'static str,
    pub attacks: &'static [Attack],
}

/// What the attacker got, or what stopped them.
type Attempt = Result<String, String>;

pub const GROUPS: &[Group] = &[
    wrong_tokens::GROUP,
    stolen_proofs::GROUP,
    wrong_people::GROUP,
    tampering::GROUP,
    fishing::GROUP,
];

pub fn all() -> impl Iterator<Item = &'static Attack> {
    GROUPS.iter().flat_map(|group| group.attacks)
}

impl Attack {
    /// Everything in place, except for what stops this attack. `None` if that cannot be switched off.
    pub fn without_guard(&self) -> Option<Protections> {
        let mut protections = Protections::default();
        match self.guard {
            Guard::Check(check) => {
                protections.skip.insert(check);
            }
            Guard::Fleet => protections.check_fleet = false,
            Guard::NewBoss => protections.check_new_boss = false,
            Guard::Pake => protections.pake = false,
            Guard::Encryption | Guard::Nothing => return None,
        }
        Some(protections)
    }
}

pub struct Outcome {
    pub succeeded: bool,
    pub summary: String,
    pub story: Story,
    pub leaks: Vec<String>,
}

pub fn run(
    attack: &Attack,
    cast: &Cast,
    protections: Protections,
    now: u64,
    dice: Dice,
) -> Result<Outcome, String> {
    let mut scene = Scene::new(cast, protections, now, dice)?;
    let attempt = (attack.run)(&mut scene);

    let (tone, title) = match attempt {
        Ok(_) => (Tone::GotThrough, "The attacker got through"),
        Err(_) => (Tone::Stopped, "The attack is stopped"),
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

/// An attack against the real protocol, and how it would have gone on without the guard.
#[derive(Serialize)]
pub struct Told {
    pub succeeded: bool,
    pub story: Story,
    pub what_if: Option<WhatIf>,
}

/// What would have happened instead, if nothing stopped the attack.
#[derive(Serialize)]
pub struct WhatIf {
    /// Everything before this step is the same. These steps come in the place of the others.
    pub from: usize,
    pub steps: Vec<Step>,
}

pub fn tell(attack: &Attack, cast: &Cast, now: u64) -> Result<Told, String> {
    let seed = OsRng.next_u64();
    let Outcome { succeeded, story, .. } =
        run(attack, cast, Protections::default(), now, Dice::new(seed))?;
    let what_if = match attack.without_guard() {
        Some(protections) => Some(what_if(run(attack, cast, protections, now, Dice::new(seed))?)),
        None => None,
    };
    Ok(Told { succeeded, story, what_if })
}

fn what_if(outcome: Outcome) -> WhatIf {
    let mut steps = outcome.story.steps;
    let from = steps.iter().position(|step| step.gap.is_some());
    let from = from.expect("the guard is missed somewhere");
    if let Some(end) = steps.last_mut().filter(|step| step.tone == Tone::GotThrough) {
        end.title = "The attacker would have got through".into();
    }
    WhatIf { from, steps: steps.split_off(from) }
}
