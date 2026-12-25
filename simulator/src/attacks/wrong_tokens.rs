//! Attacks 5, 6, 7 and 11: make a proof of your own, with a token that is not good for it.

use super::{edit, Attack, Attempt, Guard, Scene};
use crate::stand_ins::{fake_sso::FakeSso, fake_sso_keys::FORGER};
use eve_gq_protocol::identity::{Check, GqProofs, Role};
use serde_json::json;

pub const CHANGE_CHARACTER: Attack = Attack {
    id: "5",
    title: "Change the character in a proof",
    story: "The attacker has a real token of their own. They make a proof with it, and then \
            change the character in there to someone else.",
    guard: Guard::Check(Check::Signature),
    run: change_character,
};

fn change_character(scene: &mut Scene) -> Attempt {
    scene.outside_attacker();
    let boss_sid = scene.start_boss();
    let mut to_boss = scene.hello_to_boss(&boss_sid, &scene.right_room())?;
    // With only two characters, the attacker has the member's token and poses as the boss.
    let target = match scene.other.id == scene.member.id {
        true => scene.boss.clone(),
        false => scene.member.clone(),
    };
    let proof = scene.prove_with(&scene.proofs(scene.other.id), &to_boss.session, Role::Member)?;
    let sub = format!("CHARACTER:EVE:{}", target.id);
    let proof = edit(&proof, 1, json!({ "sub": sub, "name": target.name }));
    scene.prove_to_boss(&boss_sid, &mut to_boss, proof)?;
    scene.listen_to_boss(&boss_sid, &mut to_boss)
}

pub const TOKEN_FROM_ANOTHER_APP: Attack = Attack {
    id: "6",
    title: "A token from another EVE app",
    story: "The member also logged in to another EVE app, run by the attacker. So the attacker \
            has a token of that member, really signed by CCP, and uses it to pass for them. (To \
            make this work with real characters too, it is the boss's app here that has another \
            client ID.)",
    guard: Guard::Check(Check::ClientId),
    run: token_from_another_app,
};

fn token_from_another_app(scene: &mut Scene) -> Attempt {
    scene.outside_attacker();
    let boss_sid = scene.start_boss_with(|boss| boss.client_id = "another-client-id".into());
    let mut to_boss = scene.hello_to_boss(&boss_sid, &scene.right_room())?;
    let token = scene.proofs(scene.member.id);
    let proof = scene.prove_with(&token, &to_boss.session, Role::Member)?;
    scene.prove_to_boss(&boss_sid, &mut to_boss, proof)?;
    scene.listen_to_boss(&boss_sid, &mut to_boss)
}

pub const EXPIRED_TOKEN: Attack = Attack {
    id: "7",
    title: "An expired token",
    story: "A day later, the attacker finds an old token of the member in a backup.",
    guard: Guard::Check(Check::Expiry),
    run: expired_token,
};

fn expired_token(scene: &mut Scene) -> Attempt {
    scene.outside_attacker();
    let old_token = scene.proofs(scene.member.id);
    scene.stage.now += 24 * 60 * 60;
    let boss_sid = scene.start_boss();
    let mut to_boss = scene.hello_to_boss(&boss_sid, &scene.right_room())?;
    let proof = scene.prove_with(&old_token, &to_boss.session, Role::Member)?;
    scene.prove_to_boss(&boss_sid, &mut to_boss, proof)?;
    scene.listen_to_boss(&boss_sid, &mut to_boss)
}

pub const FORGE_TOKEN: Attack = Attack {
    id: "11",
    title: "Forge a token",
    story: "The attacker makes a token for the member, and signs it with a key of their own. \
            That key has the same name as CCP's.",
    guard: Guard::Check(Check::Signature),
    run: forge_token,
};

fn forge_token(scene: &mut Scene) -> Attempt {
    scene.outside_attacker();
    let boss_sid = scene.start_boss();
    let mut to_boss = scene.hello_to_boss(&boss_sid, &scene.right_room())?;
    let forger = FakeSso::new(FORGER);
    let client_id = scene.cast.client_id.clone();
    let forged = GqProofs {
        token: forger.token(&scene.member, &client_id, scene.stage.now),
        ccp_keys: vec![forger.public_key],
        client_id,
    };
    let proof = scene.prove_with(&forged, &to_boss.session, Role::Member)?;
    scene.prove_to_boss(&boss_sid, &mut to_boss, proof)?;
    scene.listen_to_boss(&boss_sid, &mut to_boss)
}
