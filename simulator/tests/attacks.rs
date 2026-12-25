//! Every attack fails, and it is the guard we say it is that stops it.

use eve_proof_of_identity::{encoding::b64, identity::Character};
use eve_proof_of_identity_simulator::{
    attacks::{all, run, tell, Attack, Guard, Outcome},
    cast::Cast,
    dice::Dice,
    protections::Protections,
    stand_ins::{fake_sso::FakeSso, fake_sso_keys::FAKE_CCP},
    story::Tone,
};
use std::collections::BTreeSet;

const NOW: u64 = 1_800_000_000;

fn attack(attack: &Attack, protections: Protections) -> Outcome {
    run(attack, &Cast::simulated(), protections, NOW, Dice::default()).unwrap()
}

/// This one works as soon as PAKE is switched off.
fn needs_only_pake(attack: &Attack) -> bool {
    attack.guard == Guard::Pake
}

fn known_limit(attack: &Attack) -> bool {
    attack.guard == Guard::Nothing
}

/// Without the guard of this attack, and possibly without PAKE too.
fn without_guard(attack: &Attack, pake: bool) -> Option<Protections> {
    let protections = attack.without_guard()?;
    Some(Protections { pake: pake && protections.pake, ..protections })
}

#[test]
fn every_attack_fails_except_for_the_known_limit() {
    for each in all() {
        let outcome = attack(each, Protections::default());
        assert_eq!(outcome.succeeded, known_limit(each), "{}: {}", each.id, outcome.summary);
    }
}

#[test]
fn without_pake_only_the_boss_is_exposed() {
    let protections = Protections { pake: false, ..Protections::default() };
    for each in all() {
        let outcome = attack(each, protections.clone());
        let expected = known_limit(each) || needs_only_pake(each);
        assert_eq!(outcome.succeeded, expected, "{}: {}", each.id, outcome.summary);
    }
}

#[test]
fn every_attack_works_when_its_guard_is_switched_off() {
    for each in all() {
        for pake in [true, false] {
            let Some(protections) = without_guard(each, pake) else {
                continue;
            };
            let outcome = attack(each, protections);
            assert!(outcome.succeeded, "{}: {}", each.id, outcome.summary);
        }
    }
}

#[test]
fn a_fake_boss_does_not_keep_the_member_from_the_real_one() {
    let fake_boss = all().find(|attack| attack.id == "pretend-to-be-boss").unwrap();
    let steps = attack(fake_boss, Protections::default()).story.steps;
    let refused = steps.iter().position(|step| step.tone == Tone::Refused).unwrap();
    assert!(steps[refused..].iter().any(|step| step.title == "Bobby is in"));
}

/// So every guard is needed: nothing else does its job as well.
#[test]
fn switching_off_all_other_guards_does_not_help() {
    let checks = all().filter_map(|attack| match attack.guard {
        Guard::Check(check) => Some(check),
        _ => None,
    });
    let checks: BTreeSet<_> = checks.collect();
    for each in all() {
        let mut protections = Protections {
            pake: each.guard == Guard::Pake,
            check_fleet: each.guard == Guard::Fleet,
            check_new_boss: each.guard == Guard::NewBoss,
            skip: checks.clone(),
        };
        if let Guard::Check(own_guard) = each.guard {
            protections.skip.remove(&own_guard);
        }
        let outcome = attack(each, protections);
        assert_eq!(outcome.succeeded, known_limit(each), "{}: {}", each.id, outcome.summary);
    }
}

#[test]
fn the_story_shows_where_the_missing_guard_would_have_stopped_it() {
    for each in all() {
        let steps = attack(each, Protections::default()).story.steps;
        assert!(steps.iter().all(|step| step.gap.is_none()), "{}", each.id);
        let refused = steps.iter().any(|step| step.tone == Tone::Refused);
        assert_eq!(refused, !known_limit(each), "{}", each.id);

        if let Some(protections) = each.without_guard() {
            let steps = attack(each, protections).story.steps;
            assert!(steps.iter().any(|step| step.gap.is_some()), "{}", each.id);
            assert!(steps.iter().all(|step| step.tone != Tone::Refused), "{}", each.id);
        }
    }
}

/// The page shows this as one story that splits, so up to there it has to be the same.
#[test]
fn the_guard_makes_the_only_difference() {
    let cast = Cast::simulated();
    for each in all() {
        let told = tell(each, &cast, NOW).unwrap();
        assert_eq!(told.what_if.is_some(), each.without_guard().is_some(), "{}", each.id);
        let Some(protections) = each.without_guard() else {
            continue;
        };
        let real = run(each, &cast, Protections::default(), NOW, Dice::new(1)).unwrap().story.steps;
        let other = run(each, &cast, protections, NOW, Dice::new(1)).unwrap().story.steps;
        let from = told.what_if.unwrap().from;
        for (a, b) in real.iter().zip(&other).take(from) {
            assert_eq!((&a.title, &a.from, &a.to), (&b.title, &b.from, &b.to), "{}", each.id);
        }
        assert_ne!(real[from].title, other[from].title, "{}", each.id);
        assert!(real[from..].iter().any(|step| step.tone == Tone::Refused), "{}", each.id);
    }
}

#[test]
fn no_attack_makes_anything_leak_in_the_open() {
    for each in all() {
        for protections in [Some(Protections::default()), without_guard(each, false)] {
            let outcome = attack(each, protections.unwrap_or_default());
            assert!(outcome.leaks.is_empty(), "{}: {:?}", each.id, outcome.leaks);
        }
    }
}

/// Characters that log in with the EVE SSO take another path, and there may be only two of them.
#[test]
fn it_is_the_same_with_two_characters_that_logged_in() {
    let sso = FakeSso::new(FAKE_CCP);
    let key = &sso.public_key;
    let jwks = serde_json::json!({ "keys": [
        { "kty": "RSA", "kid": key.kid, "n": b64(key.n.to_bytes_be()), "e": "AQAB" },
        { "kty": "EC", "kid": "not for us", "crv": "P-256" },
    ]});
    let tokens = [(9_000_000_011, "First"), (9_000_000_012, "Second")].map(|(id, name)| {
        let name = name.to_string();
        sso.token(&Character { id, name }, "our-app", NOW)
    });
    let cast = Cast::real(&jwks.to_string(), "our-app", tokens.to_vec(), NOW).unwrap();
    assert!(Cast::real(&jwks.to_string(), "other-app", tokens.to_vec(), NOW).is_err());

    for each in all() {
        let outcome = run(each, &cast, Protections::default(), NOW, Dice::default()).unwrap();
        assert_eq!(outcome.succeeded, known_limit(each), "{}: {}", each.id, outcome.summary);
        if let Some(protections) = without_guard(each, true) {
            let outcome = run(each, &cast, protections, NOW, Dice::default()).unwrap();
            assert!(outcome.succeeded, "{}: {}", each.id, outcome.summary);
        }
    }
}
