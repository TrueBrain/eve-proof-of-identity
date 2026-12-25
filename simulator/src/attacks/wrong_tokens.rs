//! Pass for someone else, with a token: make a proof with a token that is not good for it.

use super::{edit, Attack, Attempt, Group, Guard, Scene};
use crate::stand_ins::{fake_sso::FakeSso, fake_sso_keys::FORGER};
use eve_proof_of_identity::identity::{Check, GqProofs, Role};
use serde_json::json;

pub const GROUP: Group = Group {
    title: "Pass for someone else, with a token",
    attacks: &[FORGE_TOKEN, CHANGE_CHARACTER, TOKEN_FROM_ANOTHER_APP, EXPIRED_TOKEN],
};

pub const FORGE_TOKEN: Attack = Attack {
    id: "forge-token",
    title: "Forge a token",
    story: "The attacker makes a token for the member, and signs it with a key of their own. \
            That key has the same name as CCP's.",
    guard: Guard::Check(Check::Signature),
    protection:
        "Proofs are checked against the keys that CCP itself publishes. Without a signature \
         of CCP, a token is worthless.",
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

pub const CHANGE_CHARACTER: Attack = Attack {
    id: "change-character",
    title: "Change the character in a proof",
    story: "The attacker has a real token of their own. They make a proof with it, and then \
            change the character in there to someone else.",
    guard: Guard::Check(Check::Signature),
    protection:
        "The proof covers the whole token, with the name and the character ID in it. Change \
         anything, and it no longer matches with CCP's signature.",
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
    id: "token-from-another-app",
    title: "A token from another EVE app",
    story: "The member also logged in to another EVE app, run by the attacker. So the attacker \
            has a token of that member, really signed by CCP, and uses it to pass for them. (To \
            make this work with real characters too, it is the boss's app here that has another \
            client ID.)",
    guard: Guard::Check(Check::ClientId),
    protection:
        "Every token says which app it was made for. The boss only accepts tokens that were \
         made for this app.",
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
    id: "expired-token",
    title: "An expired token",
    story: "A day later, the attacker finds an old token of the member in a backup.",
    guard: Guard::Check(Check::Expiry),
    protection: "Tokens are valid for 20 minutes, and the boss looks at the clock.",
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
