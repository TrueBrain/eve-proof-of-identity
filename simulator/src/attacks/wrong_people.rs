//! Attacks 8 and 9: a real character with a good token, but not who they should be.

use super::{Attack, Attempt, Guard, Scene, SECRET_ORDER};
use crate::{settings::WeakenedProofs, stage::App, story::lane_of};
use eve_gq_protocol::{
    handshake::PENDING_TIMEOUT,
    identity::{Check, ProofSystem, Role, SessionId},
};
use rand_core::OsRng;

pub const NOT_IN_FLEET: Attack = Attack {
    id: "8",
    title: "Not in the fleet",
    story: "A real character, with the real app, but not in this fleet. Someone told them the \
            fleet ID and who the boss is.",
    guard: Guard::Fleet,
    run: not_in_fleet,
};

fn not_in_fleet(scene: &mut Scene) -> Attempt {
    // This attacker uses the normal app, so there is nothing to do by hand.
    let stranger = scene.other.clone();
    scene.fleet.remove(&stranger.id);
    scene.lanes(&lane_of(stranger.id), &stranger.name);
    let boss_sid = scene.start_boss();
    let proofs = WeakenedProofs::new(scene.proofs(stranger.id), &scene.settings);
    let (_, hello) = scene.stage.start_member(&stranger, scene.right_room(), proofs);
    scene.stage.run([hello]);

    let now = scene.stage.now + PENDING_TIMEOUT;
    scene.stage.now = now;
    if let App::Boss(boss) = &mut scene.stage.clients.get_mut(&boss_sid).expect("started").app {
        let events = boss.tick(now);
        let messages = scene.stage.tell(&boss_sid, events);
        scene.stage.run(messages);
    }
    let messages = scene.stage.say(&boss_sid, SECRET_ORDER);
    if messages.is_empty() {
        return Err("The proof was fine, but ESI never listed this character in the fleet.".into());
    }
    scene.stage.run(messages);
    Ok(format!("{} is not in the fleet, but reads “{SECRET_ORDER}”.", stranger.name))
}

pub const PRETEND_TO_BE_BOSS: Attack = Attack {
    id: "9",
    title: "Pretend to be the boss",
    story: "Someone who knows the fleet answers a member's hello before the real boss does. \
            Their token is real, but it is not the boss's.",
    guard: Guard::Check(Check::Character),
    run: pretend_to_be_boss,
};

fn pretend_to_be_boss(scene: &mut Scene) -> Attempt {
    scene.outside_attacker();
    let (member_sid, hello) = scene.start_member();
    scene.intercept(&hello);
    let proofs = scene.proofs(scene.other.id);
    let prove = |session: &SessionId| {
        let proof = proofs.prove(session, Role::Boss, &mut OsRng);
        proof.expect("the token is a good one")
    };
    let mut to_member = scene.answer_member(&member_sid, &hello, prove)?;
    let text = scene.listen_to_member(&member_sid, &mut to_member)?;
    Ok(format!("The member thinks the attacker is the boss, and tells them “{text}”."))
}
