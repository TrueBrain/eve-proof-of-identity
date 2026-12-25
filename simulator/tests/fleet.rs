//! Play with a fleet like you would on the web page.

use eve_proof_of_identity::encoding::b64;
use eve_proof_of_identity_simulator::{cast::Cast, simulation::Simulation};
use std::collections::BTreeSet;

const NOW: u64 = 1_800_000_000;
const ALICE: u64 = 9_000_000_001;
const BOBBY: u64 = 9_000_000_002;
const CAROL: u64 = 9_000_000_003;

/// Alice is the boss, Bobby is a member, and nobody has started their app yet.
fn fleet() -> Simulation {
    let mut simulation = Simulation::new(Cast::simulated(), NOW);
    simulation.start_relay().unwrap();
    simulation.create_fleet(ALICE, BTreeSet::from([ALICE, BOBBY])).unwrap();
    simulation
}

fn can_talk(simulation: &Simulation, id: u64) -> bool {
    let status = simulation.status();
    let mut characters = status["characters"].as_array().unwrap().iter();
    characters.find(|c| c["id"] == id).unwrap()["can_talk"] == true
}

fn happened(simulation: &Simulation, title: &str) -> bool {
    simulation.stage.story.steps.iter().any(|step| step.title == title)
}

#[test]
fn boss_and_member_talk_and_nothing_leaks() {
    let mut fleet = fleet();
    fleet.connect(ALICE).unwrap();
    fleet.connect(BOBBY).unwrap();
    fleet.say(ALICE, "Align to the gate").unwrap();
    fleet.say(BOBBY, "Aligned").unwrap();
    assert!(happened(&fleet, "Bobby reads: “Align to the gate”"));
    assert!(happened(&fleet, "Alice reads: “Aligned”"));
    assert_eq!(fleet.stage.story.leaks(&fleet.cast), Vec::<String>::new());
}

/// Without this, "nothing leaks" could also mean that the search does not work.
#[test]
fn the_search_for_leaks_finds_leaks() {
    let mut fleet = fleet();
    let token = fleet.cast.proofs(BOBBY, NOW).unwrap().token;
    // As if somebody forgot the encryption: a whole token, in JSON, in base64.
    let inner = serde_json::json!({ "type": "proof", "proof": token }).to_string();
    let step = fleet.stage.story.steps.last_mut().unwrap();
    step.wire = Some(serde_json::json!({ "sealed": b64(inner) }));
    let leaks = fleet.stage.story.leaks(&fleet.cast);
    assert_eq!(leaks, ["the name of Bobby", "the character ID of Bobby", "a token signature"]);
}

#[test]
fn it_does_not_matter_who_connects_first() {
    let mut fleet = fleet();
    fleet.connect(BOBBY).unwrap();
    assert!(!can_talk(&fleet, BOBBY));
    fleet.connect(ALICE).unwrap();
    assert!(can_talk(&fleet, BOBBY));
}

#[test]
fn joining_and_leaving_takes_until_esi_is_asked_again() {
    let mut fleet = fleet();
    fleet.connect(ALICE).unwrap();
    assert!(fleet.connect(CAROL).is_err());

    fleet.set_in_fleet(CAROL, true).unwrap();
    fleet.connect(CAROL).unwrap();
    assert!(!can_talk(&fleet, CAROL));
    fleet.wait(5).unwrap();
    assert!(can_talk(&fleet, CAROL));

    fleet.set_in_fleet(CAROL, false).unwrap();
    assert!(can_talk(&fleet, ALICE));
    fleet.wait(5).unwrap();
    assert!(!can_talk(&fleet, ALICE));
}

#[test]
fn everyone_starts_again_with_a_new_boss() {
    let mut fleet = fleet();
    fleet.connect(ALICE).unwrap();
    fleet.connect(BOBBY).unwrap();
    fleet.change_boss(BOBBY).unwrap();
    // Nobody asked ESI yet.
    fleet.say(ALICE, "I am still here").unwrap();
    assert!(happened(&fleet, "Bobby reads: “I am still here”"));

    fleet.wait(5).unwrap();
    assert!(can_talk(&fleet, ALICE) && can_talk(&fleet, BOBBY));
    fleet.say(BOBBY, "I am in charge now").unwrap();
    assert!(happened(&fleet, "Alice reads: “I am in charge now”"));
}

#[test]
fn a_boss_who_leaves_the_fleet_is_out() {
    let mut fleet = fleet();
    fleet.set_in_fleet(CAROL, true).unwrap();
    for id in [ALICE, BOBBY, CAROL] {
        fleet.connect(id).unwrap();
    }
    fleet.set_in_fleet(ALICE, false).unwrap();
    fleet.wait(5).unwrap();
    assert!(fleet.say(ALICE, "Follow me").is_err());
    fleet.say(BOBBY, "I am in charge now").unwrap();
    assert!(happened(&fleet, "Carol reads: “I am in charge now”"));
    assert!(!happened(&fleet, "Alice reads: “I am in charge now”"));

    fleet.set_in_fleet(CAROL, false).unwrap();
    assert!(fleet.set_in_fleet(BOBBY, false).is_err(), "nobody left to take over");
}

#[test]
fn someone_who_came_back_too_late_gets_in_after_all() {
    let mut fleet = fleet();
    fleet.connect(ALICE).unwrap();
    // Carol is gone again before ESI lists them, so the boss gives up.
    fleet.set_in_fleet(CAROL, true).unwrap();
    fleet.connect(CAROL).unwrap();
    fleet.set_in_fleet(CAROL, false).unwrap();
    fleet.wait(90).unwrap();
    assert!(happened(&fleet, "Goodbye"));

    fleet.set_in_fleet(CAROL, true).unwrap();
    fleet.wait(5).unwrap();
    assert!(can_talk(&fleet, CAROL));
}

/// Waiting is only pretended, so it should not make tokens expire.
#[test]
fn tokens_survive_a_lot_of_waiting() {
    let mut fleet = fleet();
    for _ in 0..20 {
        fleet.wait(90).unwrap();
    }
    fleet.connect(ALICE).unwrap();
    fleet.connect(BOBBY).unwrap();
    assert!(can_talk(&fleet, BOBBY));
}
