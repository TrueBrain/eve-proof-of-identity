//! One complete handshake with every value written out, in vectors/handshake.json.
//!
//! A port to another language is right if it gets the same values from the same inputs. The frames
//! alone would do, but the steps in between tell you *where* it goes wrong.
//!
//! After a deliberate change to the protocol: `UPDATE_VECTORS=1 cargo test --test vectors`

mod common;

use common::*;
use eve_gq_protocol::{
    boss::Boss,
    encoding::b64,
    event::{Context, Event},
    member::Member,
    pake::{starting_point, KeyShare},
    proof::{Expected, GqProofs, ProofSystem, Report, Role, SessionId},
    room::Room,
    session::{derive_keys, session_id, Ends},
    wire::{Frame, Sid},
};
use rand_core::CryptoRngCore;
use serde_json::json;
use std::{cell::RefCell, collections::BTreeSet};

const ALICE: u64 = 90_000_001;
const BOB: u64 = 90_000_002;
const FLEET: u64 = 1_099_511_627_776;
const BOSS_RANDOM: u64 = 1_000_000;

/// Remembers the proof it made, as the frames only have it encrypted.
struct Recorder {
    inner: GqProofs,
    made: RefCell<String>,
}

impl ProofSystem for Recorder {
    fn prove(
        &self,
        session: &SessionId,
        role: Role,
        rng: &mut dyn CryptoRngCore,
    ) -> Result<String, String> {
        let proof = self.inner.prove(session, role, rng)?;
        self.made.replace(proof.clone());
        Ok(proof)
    }
    fn verify(&self, proof: &str, expected: &Expected, now: u64) -> Report {
        self.inner.verify(proof, expected, now)
    }
}

fn recorder(id: u64, name: &str) -> Recorder {
    let token = token(&claims(id, name));
    let inner = GqProofs {
        token,
        ccp_keys: vec![jwk()],
        client_id: CLIENT_ID.into(),
    };
    Recorder {
        inner,
        made: RefCell::default(),
    }
}

fn sent(events: Vec<Event>) -> Frame {
    let mut frames = events.into_iter().filter_map(|event| match event {
        Event::Send { frame, .. } => Some(frame),
        _ => None,
    });
    frames.next().expect("a frame")
}

#[test]
fn handshake() {
    let (boss_sid, member_sid): (Sid, Sid) = ("boss-sid".into(), "member-sid".into());
    let (alice, bob) = (recorder(ALICE, "Alice"), recorder(BOB, "Bob"));
    let (mut boss_random, mut member_random) = (
        TestRandom::starting_at(BOSS_RANDOM),
        TestRandom::starting_at(0),
    );
    let room = Room::new(FLEET, ALICE);

    // The handshake itself.
    let mut boss_ctx = Context {
        proofs: &alice,
        now: NOW,
        rng: &mut boss_random,
    };
    let mut member_ctx = Context {
        proofs: &bob,
        now: NOW,
        rng: &mut member_random,
    };
    let mut boss = Boss::new(room.clone(), boss_sid.clone(), BTreeSet::from([ALICE, BOB]));
    let (mut member, hello) = Member::new(room.clone(), member_sid.clone(), &mut member_ctx);
    let reply = sent(boss.receive(&member_sid, &hello, &mut boss_ctx));
    let proof = sent(member.receive(&boss_sid, &reply, &mut member_ctx));
    let ready = sent(boss.receive(&member_sid, &proof, &mut boss_ctx));
    member.receive(&boss_sid, &ready, &mut member_ctx);
    let order = sent(boss.say("Align to the gate"));
    let answer = sent(vec![member.say("Aligned").unwrap()]);

    // The same once more by hand, for the values in between.
    let start = starting_point(&room.secret, &room.id, member_sid.as_bytes());
    let member_share = KeyShare::new(&start, &mut TestRandom::starting_at(0));
    let boss_share = KeyShare::new(&start, &mut TestRandom::starting_at(BOSS_RANDOM));
    let agreed = member_share.agree(Role::Member, &boss_share.public, member_sid.as_bytes());
    let agreed = agreed.unwrap();
    let ends = Ends {
        member: &member_sid,
        boss: &boss_sid,
    };
    let session = session_id(&room, &ends, &member_share.public, &boss_share.public);
    let keys = derive_keys(&agreed, &session);

    let vectors = json!({
        "about": "See protocol/tests/vectors.rs. Bytes are in base64url without padding.",
        "about_random": "Random bytes are SHA-256(n) | SHA-256(n+1) | ..., with n an 8-byte big-endian number. First 64 bytes for the key share, then the numbers r of the GQ proof, 272 bytes each.",
        "inputs": {
            "fleet_id": FLEET,
            "boss_character_id": ALICE,
            "now": NOW,
            "client_id": CLIENT_ID,
            "boss_sid": boss_sid,
            "member_sid": member_sid,
            "boss_random_n": BOSS_RANDOM,
            "member_random_n": 0,
            "boss_token": alice.inner.token,
            "member_token": bob.inner.token,
        },
        "n": b64(jwk().n.to_bytes_be()),
        "room_id": b64(room.id),
        "room_secret": b64(&room.secret),
        "starting_point": b64(start.compress().as_bytes()),
        "agreed": b64(agreed),
        "session_id": b64(session.0),
        "key_boss_to_member": b64(keys.boss_to_member),
        "key_member_to_boss": b64(keys.member_to_boss),
        "boss_proof": *alice.made.borrow(),
        "member_proof": *bob.made.borrow(),
        "frames": {
            "1_hello": hello,
            "2_reply": reply,
            "3_proof": proof,
            "4_ready": ready,
            "5_text_from_boss": order,
            "6_text_from_member": answer,
        },
    });
    let vectors = serde_json::to_string_pretty(&vectors).unwrap() + "\n";

    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/vectors/handshake.json");
    if std::env::var_os("UPDATE_VECTORS").is_some() {
        std::fs::write(path, &vectors).unwrap();
    }
    let committed = std::fs::read_to_string(path).unwrap();
    assert!(
        committed == vectors,
        "vectors/handshake.json no longer matches the protocol"
    );
}
