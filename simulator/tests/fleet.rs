//! Play with a fleet like you would on the web page.

use eve_gq_simulator::{cast::Cast, settings::Settings, simulation::Simulation};
use std::collections::BTreeSet;

const NOW: u64 = 1_800_000_000;
const ALICE: u64 = 9_000_000_001;
const BOBBY: u64 = 9_000_000_002;
const CAROL: u64 = 9_000_000_003;

/// Alice is the boss, Bobby is a member, and nobody has started their app yet.
fn fleet() -> Simulation {
    let mut simulation = Simulation::new(Cast::simulated(), Settings::default(), NOW);
    simulation.start_relay().unwrap();
    simulation
        .create_fleet(ALICE, BTreeSet::from([ALICE, BOBBY]))
        .unwrap();
    simulation
}

fn can_talk(simulation: &Simulation, id: u64) -> bool {
    let status = simulation.status();
    let mut characters = status["characters"].as_array().unwrap().iter();
    characters.find(|c| c["id"] == id).unwrap()["can_talk"] == true
}

fn happened(simulation: &Simulation, title: &str) -> bool {
    simulation
        .stage
        .story
        .steps
        .iter()
        .any(|step| step.title == title)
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
    let proofs = fleet.cast.proofs(BOBBY, NOW).unwrap();
    let step = fleet.stage.story.steps.last_mut().unwrap();
    let (rest, signature) = proofs.token.rsplit_once('.').unwrap();
    let payload = rest.split('.').nth(1).unwrap();
    step.wire = Some(serde_json::json!({ "body": [payload, signature] }));
    let leaks = fleet.stage.story.leaks(&fleet.cast);
    assert!(leaks.contains(&"the name of Bobby".to_string()));
    assert!(leaks.contains(&"the character ID of Bobby".to_string()));
    assert!(leaks.contains(&"a token signature".to_string()));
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
    assert!(can_talk(&fleet, ALICE) && can_talk(&fleet, BOBBY));
    fleet.say(BOBBY, "I am in charge now").unwrap();
    assert!(happened(&fleet, "Alice reads: “I am in charge now”"));
}
