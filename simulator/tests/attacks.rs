//! Every attack fails, and it is the guard we say it is that stops it.

use eve_gq_protocol::{encoding::b64, proof::Character};
use eve_gq_simulator::{
    attacks::{run, Attack, Guard, Outcome, ATTACKS},
    cast::Cast,
    fake_sso::FakeSso,
    fake_sso_keys::FAKE_CCP,
    settings::Settings,
};
use std::collections::BTreeSet;

const NOW: u64 = 1_800_000_000;

fn attack(attack: &Attack, settings: &Settings) -> Outcome {
    run(attack.id, &Cast::simulated(), settings, NOW).unwrap()
}

/// This one works as soon as PAKE is switched off.
fn needs_only_pake(attack: &Attack) -> bool {
    attack.guard == Guard::Pake
}

fn known_limit(attack: &Attack) -> bool {
    attack.guard == Guard::Nothing
}

/// The settings with only the guard of this attack switched off, if it can be.
fn without_guard(attack: &Attack, pake: bool) -> Option<Settings> {
    let mut settings = Settings {
        pake,
        ..Settings::default()
    };
    match attack.guard {
        Guard::Check(check) => {
            settings.skip.insert(check);
        }
        Guard::Fleet => settings.check_fleet = false,
        Guard::Pake => settings.pake = false,
        Guard::Encryption | Guard::Nothing => return None,
    }
    Some(settings)
}

#[test]
fn every_attack_fails_except_for_the_known_limit() {
    for each in ATTACKS {
        let outcome = attack(each, &Settings::default());
        assert_eq!(
            outcome.succeeded,
            known_limit(each),
            "{}: {}",
            each.id,
            outcome.summary
        );
    }
}

#[test]
fn without_pake_only_the_boss_is_exposed() {
    let settings = Settings {
        pake: false,
        ..Settings::default()
    };
    for each in ATTACKS {
        let outcome = attack(each, &settings);
        let expected = known_limit(each) || needs_only_pake(each);
        assert_eq!(
            outcome.succeeded, expected,
            "{}: {}",
            each.id, outcome.summary
        );
    }
}

#[test]
fn every_attack_works_when_its_guard_is_switched_off() {
    for each in ATTACKS {
        for pake in [true, false] {
            let Some(settings) = without_guard(each, pake) else {
                continue;
            };
            let outcome = attack(each, &settings);
            assert!(outcome.succeeded, "{}: {}", each.id, outcome.summary);
        }
    }
}

/// So every guard is needed: nothing else does its job as well.
#[test]
fn switching_off_all_other_guards_does_not_help() {
    let checks = ATTACKS.iter().filter_map(|attack| match attack.guard {
        Guard::Check(check) => Some(check),
        _ => None,
    });
    let checks: BTreeSet<_> = checks.collect();
    for each in ATTACKS {
        let mut settings = Settings {
            pake: each.guard == Guard::Pake,
            check_fleet: each.guard == Guard::Fleet,
            skip: checks.clone(),
        };
        if let Guard::Check(own_guard) = each.guard {
            settings.skip.remove(&own_guard);
        }
        let outcome = attack(each, &settings);
        assert_eq!(
            outcome.succeeded,
            known_limit(each),
            "{}: {}",
            each.id,
            outcome.summary
        );
    }
}

#[test]
fn no_attack_makes_anything_leak_in_the_open() {
    for each in ATTACKS {
        for settings in [Some(Settings::default()), without_guard(each, false)] {
            let outcome = attack(each, &settings.unwrap_or_default());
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

    for each in ATTACKS {
        let outcome = run(each.id, &cast, &Settings::default(), NOW).unwrap();
        assert_eq!(
            outcome.succeeded,
            known_limit(each),
            "{}: {}",
            each.id,
            outcome.summary
        );
        if let Some(settings) = without_guard(each, true) {
            let outcome = run(each.id, &cast, &settings, NOW).unwrap();
            assert!(outcome.succeeded, "{}: {}", each.id, outcome.summary);
        }
    }
}
