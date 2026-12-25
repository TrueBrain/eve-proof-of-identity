//! Go where you do not belong: a real character with a good token, but not who they should be.

use super::{Attack, Attempt, Group, Guard, Scene, SECRET_ORDER};
use crate::{
    protections::WeakenedProofs,
    stage::App,
    story::{lane_of, Tone},
};
use eve_proof_of_identity::{
    handshake::PENDING_TIMEOUT,
    identity::{Check, ProofSystem, Role, SessionId},
};

pub const GROUP: Group = Group {
    title: "Go where you do not belong",
    attacks: &[NOT_IN_FLEET, PRETEND_TO_BE_BOSS, OLD_BOSS_STAYS],
};

pub const NOT_IN_FLEET: Attack = Attack {
    id: "not-in-fleet",
    title: "Not in the fleet",
    story: "A real character, with the real app, but not in this fleet. Someone told them the \
            fleet ID and who the boss is.",
    guard: Guard::Fleet,
    protection: "The boss asks ESI who is in the fleet, and lets in nobody else.",
    run: not_in_fleet,
};

fn not_in_fleet(scene: &mut Scene) -> Attempt {
    // This attacker uses the normal app, so there is nothing to do by hand.
    let stranger = scene.other.clone();
    scene.fleet.remove(&stranger.id);
    scene.stage.outsiders.insert(stranger.id);
    scene.lanes(&lane_of(stranger.id), &stranger.name);
    let boss_sid = scene.start_boss();
    let proofs = WeakenedProofs::new(scene.proofs(stranger.id), &scene.protections);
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
    id: "pretend-to-be-boss",
    title: "Pretend to be the boss",
    story: "Someone who knows the fleet answers a member's hello before the real boss does. \
            Their token is real, but it is not the boss's.",
    guard: Guard::Check(Check::Character),
    protection:
        "The member asks ESI who the boss is, and only accepts a proof from that character. Other \
         answers are ignored, so the real boss still gets through.",
    run: pretend_to_be_boss,
};

fn pretend_to_be_boss(scene: &mut Scene) -> Attempt {
    scene.outside_attacker();
    let boss_sid = scene.start_boss();
    let (member_sid, hello) = scene.start_member();
    scene.intercept(&hello);
    let proofs = scene.proofs(scene.other.id);
    let mut dice = scene.stage.dice.clone();
    let prove = |session: &SessionId| {
        let proof = proofs.prove(session, Role::Boss, &mut dice);
        proof.expect("the token is a good one")
    };
    let mut to_member = match scene.answer_member(&member_sid, &hello, prove) {
        Ok(fooled) => fooled,
        Err(why) => {
            // The real boss was just slower. The member is still waiting for them.
            let hello =
                hello.titled("The hello reaches the real boss", "The boss was just slower.");
            let reply = scene.send(&hello, &boss_sid);
            scene.stage.run(reply);
            return Err(format!("{why} The real boss still gets through."));
        }
    };
    let text = scene.listen_to_member(&member_sid, &mut to_member)?;
    Ok(format!("The member thinks the attacker is the boss, and tells them “{text}”."))
}

pub const OLD_BOSS_STAYS: Attack = Attack {
    id: "old-boss-stays",
    title: "Old boss stays on",
    story: "The boss hands the fleet to someone else, but keeps their app connected. The \
            sessions with the members are still open.",
    guard: Guard::NewBoss,
    protection: "Members keep asking ESI who the boss is. If that changes, they close the session \
                 themselves: an old boss cannot be trusted to do so.",
    run: old_boss_stays,
};

fn old_boss_stays(scene: &mut Scene) -> Attempt {
    // With only two characters, the member is also the one who takes over.
    let (old_boss, new_boss) = (scene.other.clone(), scene.boss.clone());
    let member = match old_boss.id == scene.member.id {
        true => new_boss.clone(),
        false => scene.member.clone(),
    };
    scene.lanes(&lane_of(old_boss.id), &old_boss.name);

    // Nothing wrong so far: a normal boss, a normal member, and normal apps.
    let room = scene.protections.room(scene.fleet_id, old_boss.id);
    let proofs = WeakenedProofs::new(scene.proofs(old_boss.id), &scene.protections);
    let old_boss_sid = scene.stage.start_boss(&old_boss, room.clone(), scene.fleet.clone(), proofs);
    let proofs = WeakenedProofs::new(scene.proofs(member.id), &scene.protections);
    let (member_sid, hello) = scene.stage.start_member(&member, room, proofs);
    scene.stage.run([hello]);

    let title = format!("{} is the new boss", new_boss.name);
    let explain =
        "This happens in the game. The app of the old boss should step down now, but this \
                   one does not.";
    scene.stage.story.step(&lane_of(new_boss.id), Tone::Neutral, &title, explain);

    if scene.protections.check_new_boss {
        if let App::Member(app) =
            &mut scene.stage.clients.get_mut(&member_sid).expect("started").app
        {
            let events = app.esi_says(Some((scene.fleet_id, new_boss.id)));
            let messages = scene.stage.tell(&member_sid, events);
            scene.stage.run(messages);
        }
    } else {
        let title = format!("{} stays connected", member.name);
        let explain = "Their app only asked ESI who the boss is when it connected.";
        let step = scene.stage.story.step(&lane_of(member.id), Tone::LetThrough, &title, explain);
        step.gap = Some("The fleet has another boss.".into());
    }

    let orders = scene.stage.say(&old_boss_sid, SECRET_ORDER);
    scene.stage.run(orders);
    let texts = scene.stage.say(&member_sid, "My cloak is broken");
    if texts.is_empty() {
        return Err(format!("{} sees in ESI that the fleet has another boss.", member.name));
    }
    scene.stage.run(texts);
    Ok(format!(
        "{} is not the boss any more, but {} still follows their orders, and tells them everything.",
        old_boss.name, member.name
    ))
}
