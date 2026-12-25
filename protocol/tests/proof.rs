//! For every line of the check: a proof on which only that line fails.

mod common;

use common::*;
use eve_gq_protocol::{
    encoding::{b64, unb64},
    proof::{Check, Expected, GqProofs, ProofSystem, Report, Role, SessionId},
};
use serde_json::{json, Value};

const SESSION: SessionId = SessionId([7; 32]);
const BOB: u64 = 90_000_002;

const EXPECTED: Expected = Expected {
    session: SESSION,
    role: Role::Member,
    character: Some(BOB),
};

fn proofs(token: String) -> GqProofs {
    GqProofs {
        token,
        ccp_keys: vec![jwk()],
        client_id: CLIENT_ID.into(),
    }
}

fn prove(claims: &Value) -> String {
    let proofs = proofs(token(claims));
    proofs
        .prove(&SESSION, Role::Member, &mut TestRandom::default())
        .unwrap()
}

fn verify(proof: &str) -> Report {
    proofs(String::new()).verify(proof, &EXPECTED, NOW)
}

fn failed(report: &Report) -> Vec<Check> {
    let failed = report.checks.iter().filter(|check| !check.passed);
    failed.map(|check| check.check).collect()
}

/// Bob's claims, with one of them changed before CCP signs them.
fn with(claim: &str, value: Value) -> Value {
    let mut claims = claims(BOB, "Bob");
    claims[claim] = value;
    claims
}

/// Change one part of a finished proof, as an attacker would.
fn edit(proof: &str, part: usize, field: &str, value: Value) -> String {
    let mut parts: Vec<String> = proof.split('.').map(String::from).collect();
    let mut json: Value = serde_json::from_slice(&unb64(&parts[part]).unwrap()).unwrap();
    json[field] = value;
    parts[part] = b64(json.to_string());
    parts.join(".")
}

#[test]
fn an_honest_proof_is_accepted() {
    let report = verify(&prove(&claims(BOB, "Bob")));
    assert_eq!(failed(&report), []);
    assert_eq!(report.accepted().unwrap().id, BOB);
    assert_eq!(report.accepted().unwrap().name, "Bob");
}

#[test]
fn the_signature_is_not_in_the_proof() {
    let token = token(&claims(BOB, "Bob"));
    let signature = token.rsplit('.').next().unwrap();
    assert!(!prove(&claims(BOB, "Bob")).contains(signature));
}

#[test]
fn made_for_another_session() {
    let expected = Expected {
        session: SessionId([8; 32]),
        ..EXPECTED
    };
    let report = proofs(String::new()).verify(&prove(&claims(BOB, "Bob")), &expected, NOW);
    assert_eq!(failed(&report), [Check::Session]);
}

#[test]
fn made_for_another_role() {
    let expected = Expected {
        role: Role::Boss,
        ..EXPECTED
    };
    let report = proofs(String::new()).verify(&prove(&claims(BOB, "Bob")), &expected, NOW);
    assert_eq!(failed(&report), [Check::Role]);
}

#[test]
fn issued_by_someone_else() {
    let report = verify(&prove(&with("iss", json!("https://example.com"))));
    assert_eq!(failed(&report), [Check::Issuer]);
}

#[test]
fn issued_to_another_app() {
    let other_azp = verify(&prove(&with("azp", json!("other-app"))));
    let other_aud = verify(&prove(&with("aud", json!(["other-app", "EVE Online"]))));
    let not_eve = verify(&prove(&with("aud", json!([CLIENT_ID]))));
    let not_a_list = verify(&prove(&with("aud", json!(CLIENT_ID))));
    for report in [other_azp, other_aud, not_eve, not_a_list] {
        assert_eq!(failed(&report), [Check::ClientId]);
    }
}

#[test]
fn expired() {
    assert_eq!(failed(&verify(&prove(&with("exp", json!(NOW - 59))))), []);
    assert_eq!(
        failed(&verify(&prove(&with("exp", json!(NOW - 60))))),
        [Check::Expiry]
    );
}

#[test]
fn another_character() {
    let report = verify(&prove(&claims(90_000_003, "Carol")));
    assert_eq!(failed(&report), [Check::Character]);
}

#[test]
fn edited_after_proving() {
    let proof = prove(&claims(BOB, "Bob"));
    let edits = [
        edit(&proof, 0, "extra", json!(1)),
        edit(&proof, 1, "name", json!("Alice")),
    ];
    for edited in edits {
        let report = verify(&edited);
        assert_eq!(failed(&report), [Check::Signature]);
        assert!(report.accepted().is_none());
    }
}

#[test]
fn unreadable() {
    let good = prove(&claims(BOB, "Bob"));
    let hs256 = b64(json!({"alg": "HS256", "kid": "JWT-Signature-Key"}).to_string());
    let unknown_key = b64(json!({"alg": "RS256", "kid": "who?"}).to_string());
    let bad = [
        String::new(),
        "a.b.c".into(),
        format!("{good}.more"),
        edit(&good, 0, "alg", json!("RS256")),
        edit(&good, 0, "eve_gq_role", json!("admiral")),
        edit(&good, 0, "kid", json!(hs256)),
        edit(&good, 0, "kid", json!(unknown_key)),
        edit(&good, 1, "sub", json!("CORPORATION:EVE:90000002")),
        edit(&good, 1, "exp", json!("tomorrow")),
    ];
    for proof in bad {
        let report = verify(&proof);
        assert_eq!(failed(&report), [Check::Format], "{proof}");
        assert!(report.accepted().is_none());
    }
}

#[test]
fn a_token_that_ccp_did_not_sign_cannot_be_proven() {
    let mut token = token(&claims(BOB, "Bob"));
    let from = token.len() - 20;
    token.replace_range(from..from + 4, "AAAA");
    let result = proofs(token).prove(&SESSION, Role::Member, &mut TestRandom::default());
    assert!(result.is_err());
}
