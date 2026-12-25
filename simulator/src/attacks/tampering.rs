//! Mess with the messages: a boss and a member trust each other, and the relay sits in between.

use super::{Attack, Attempt, Group, Guard, Scene};
use crate::{
    stage::Message,
    story::{lane_of, Tone},
};
use eve_proof_of_identity::messages::{Frame, Sid};

pub const GROUP: Group = Group {
    title: "Mess with the messages",
    attacks: &[CHANGE_MESSAGE, REPEAT_MESSAGE, REORDER_MESSAGES],
};

pub const CHANGE_MESSAGE: Attack = Attack {
    id: "change-message",
    title: "Change a message",
    story: "The relay flips a single bit in an encrypted message.",
    guard: Guard::Encryption,
    protection: "A message that was changed can no longer be decrypted. This is part of how the \
                 encryption works, so it cannot be switched off.",
    run: change_message,
};

fn change_message(scene: &mut Scene) -> Attempt {
    let (boss_sid, member_sid) = honest_handshake(scene);
    let mut messages = scene.stage.say(&member_sid, "Warp me out");
    let mut message = messages.remove(0);
    if let Frame::Sealed { sealed } = &mut message.frame {
        sealed[20] ^= 1;
    }
    tampered(scene, &message, &boss_sid, "A message with one bit flipped")
}

pub const REPEAT_MESSAGE: Attack = Attack {
    id: "repeat-message",
    title: "Repeat a message",
    story: "The relay cannot read the messages, but it can deliver one twice.",
    guard: Guard::Encryption,
    protection:
        "Messages are numbered, and each of them can be decrypted only once. This is part of \
         how the encryption works, so it cannot be switched off.",
    run: repeat_message,
};

fn repeat_message(scene: &mut Scene) -> Attempt {
    let (boss_sid, member_sid) = honest_handshake(scene);
    let mut messages = scene.stage.say(&member_sid, "Warp me out");
    let message = messages.remove(0);
    scene.send(&message, &boss_sid);
    tampered(scene, &message, &boss_sid, "The same message again")
}

pub const REORDER_MESSAGES: Attack = Attack {
    id: "reorder-messages",
    title: "Reorder messages",
    story: "The relay delivers the second message first.",
    guard: Guard::Encryption,
    protection:
        "Messages are numbered, and can only be decrypted in the right order. This is part of \
         how the encryption works, so it cannot be switched off.",
    run: reorder_messages,
};

fn reorder_messages(scene: &mut Scene) -> Attempt {
    let (boss_sid, member_sid) = honest_handshake(scene);
    let _first = scene.stage.say(&member_sid, "Do not warp");
    let second = scene.stage.say(&member_sid, "Never mind, warp");
    tampered(scene, &second[0], &boss_sid, "The second message, before the first")
}

/// A boss and a member who finish the handshake undisturbed.
fn honest_handshake(scene: &mut Scene) -> (Sid, Sid) {
    scene.evil_relay();
    let boss_sid = scene.start_boss();
    let (member_sid, hello) = scene.start_member();
    scene.stage.run([hello]);
    (boss_sid, member_sid)
}

/// Deliver a message that the relay messed with. The attack works if the boss still reads it.
fn tampered(scene: &mut Scene, message: &Message, boss_sid: &Sid, title: &str) -> Attempt {
    let mut message = message.clone();
    message.title = title.into();
    message.explain = "The relay did this. Does the boss notice?".into();
    message.inside = None;
    scene.stage.show(&message, vec![lane_of(scene.boss.id)]);
    let steps = scene.stage.story.steps.len();
    let answer = scene.stage.deliver(boss_sid, &message.from, &message.frame);
    let boss_read_it =
        scene.stage.story.steps[steps..].iter().any(|step| step.tone == Tone::LetThrough);
    scene.stage.run(answer);
    match boss_read_it {
        true => Ok("The boss reads it as if nothing happened.".into()),
        false => Err("The boss cannot decrypt it, and closes the session. So a relay can \
                      always break a connection, but never change what is said."
            .into()),
    }
}
