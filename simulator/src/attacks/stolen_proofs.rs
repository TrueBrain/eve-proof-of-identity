//! Pass for someone else, with their proof: use a proof that someone else made.

use super::{edit, Attack, Attempt, Group, Guard, Scene};
use crate::stage::message;
use eve_proof_of_identity::{
    encoding::b64,
    identity::{Check, SessionId},
    messages::{Frame, Inner},
};
use serde_json::json;

pub const GROUP: Group = Group {
    title: "Pass for someone else, with their proof",
    attacks: &[REPLAY_OLD_PROOF, EDIT_SESSION, SEND_PROOF_BACK, RELAY_IN_THE_MIDDLE],
};

pub const REPLAY_OLD_PROOF: Attack = Attack {
    id: "replay-old-proof",
    title: "Replay an old proof",
    story: "The relay got hold of the boss's proof in an earlier session. It now shows that \
            proof to a member, to pass for the boss.",
    guard: Guard::Check(Check::Session),
    protection: "Every proof is made for one session. In any other session it is worthless.",
    run: replay_old_proof,
};

fn replay_old_proof(scene: &mut Scene) -> Attempt {
    scene.evil_relay();
    let boss_sid = scene.start_boss();
    let recorded = scene.hello_to_boss(&boss_sid, &scene.right_room())?.boss_proof;

    let (member_sid, hello) = scene.start_member();
    scene.intercept(&hello);
    let mut to_member = scene.answer_member(&member_sid, &hello, |_| recorded)?;
    let text = scene.listen_to_member(&member_sid, &mut to_member)?;
    Ok(format!("The member thinks the relay is the boss, and tells it “{text}”."))
}

pub const EDIT_SESSION: Attack = Attack {
    id: "edit-session",
    title: "Edit the session in an old proof",
    story: "Like replaying an old proof, but the relay first changes the session ID in the old proof to that \
            of the new session.",
    guard: Guard::Check(Check::Signature),
    protection: "The session is part of what the proof covers. Change it, and the proof no longer \
                 holds.",
    run: edit_session,
};

fn edit_session(scene: &mut Scene) -> Attempt {
    scene.evil_relay();
    let boss_sid = scene.start_boss();
    let recorded = scene.hello_to_boss(&boss_sid, &scene.right_room())?.boss_proof;

    let (member_sid, hello) = scene.start_member();
    scene.intercept(&hello);
    let edit =
        |session: &SessionId| edit(&recorded, 0, json!({ "eve_proof_session": b64(session.0) }));
    let mut to_member = scene.answer_member(&member_sid, &hello, edit)?;
    let text = scene.listen_to_member(&member_sid, &mut to_member)?;
    Ok(format!("The member thinks the relay is the boss, and tells it “{text}”."))
}

pub const SEND_PROOF_BACK: Attack = Attack {
    id: "send-proof-back",
    title: "Send the boss's proof back",
    story: "The attacker has no token at all. It says hello, receives the boss's proof, and \
            sends that same proof back as its own. The session is right, and so is CCP's \
            signature.",
    guard: Guard::Check(Check::Role),
    protection:
        "Every proof says in which role it was made. The boss wants to see one from a member, \
         and this one was made by a boss.",
    run: send_proof_back,
};

fn send_proof_back(scene: &mut Scene) -> Attempt {
    scene.outside_attacker();
    let boss_sid = scene.start_boss();
    let mut to_boss = scene.hello_to_boss(&boss_sid, &scene.right_room())?;
    let proof = to_boss.boss_proof.clone();
    scene.prove_to_boss(&boss_sid, &mut to_boss, proof)?;
    scene.listen_to_boss(&boss_sid, &mut to_boss)
}

pub const RELAY_IN_THE_MIDDLE: Attack = Attack {
    id: "relay-in-the-middle",
    title: "Relay in the middle",
    story: "A malicious relay, which already knows who the boss is, swaps the key shares for its \
            own. It does one handshake with the boss and one with the member, and passes on the \
            proofs.",
    guard: Guard::Check(Check::Session),
    protection:
        "With a relay in the middle there are two sessions: one with the boss, and one with \
         the member. A proof that was made for the one is worthless in the other.",
    run: relay_in_the_middle,
};

fn relay_in_the_middle(scene: &mut Scene) -> Attempt {
    scene.evil_relay();
    let boss_sid = scene.start_boss();
    let (member_sid, hello) = scene.start_member();
    scene.intercept(&hello);

    // The relay says hello to the boss itself, and shows the boss's answer to the member.
    let mut to_boss = scene.hello_to_boss(&boss_sid, &scene.right_room())?;
    let proof = to_boss.boss_proof.clone();
    let mut to_member = scene.answer_member(&member_sid, &hello, |_| proof)?;

    // Both sides are fooled. Now pass on everything, and read along.
    let proof = to_member.member_proof.clone();
    scene.prove_to_boss(&boss_sid, &mut to_boss, proof)?;
    let text = scene.listen_to_member(&member_sid, &mut to_member)?;
    let frame = Frame::Sealed { sealed: to_boss.channel.seal(&Inner::Text { text: text.clone() }) };
    let forward = message::text(to_boss.sid.clone(), boss_sid.clone(), frame, &text);
    scene.send(&forward, &boss_sid);
    Ok(format!("The relay sits in the middle and reads everything, such as “{text}”."))
}
