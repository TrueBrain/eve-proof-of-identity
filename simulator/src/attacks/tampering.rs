//! Attacks 10a to 10c: mess with the messages between a boss and a member who trust each other.

use super::{Attack, Attempt, Guard, Scene};
use crate::{
    stage::Message,
    story::{lane_of, Tone},
};
use eve_gq_protocol::messages::{Frame, Sid};

pub const REPEAT_MESSAGE: Attack = Attack {
    id: "10a",
    title: "Repeat a message",
    story: "The relay cannot read the messages, but it can deliver one twice.",
    guard: Guard::Encryption,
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
    id: "10b",
    title: "Reorder messages",
    story: "The relay delivers the second message first.",
    guard: Guard::Encryption,
    run: reorder_messages,
};

fn reorder_messages(scene: &mut Scene) -> Attempt {
    let (boss_sid, member_sid) = honest_handshake(scene);
    let _first = scene.stage.say(&member_sid, "Do not warp");
    let second = scene.stage.say(&member_sid, "Never mind, warp");
    tampered(scene, &second[0], &boss_sid, "The second message, before the first")
}

pub const CHANGE_MESSAGE: Attack = Attack {
    id: "10c",
    title: "Change a message",
    story: "The relay flips a single bit in an encrypted message.",
    guard: Guard::Encryption,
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
    let boss_read_it = scene.stage.story.steps[steps..].iter().any(|step| step.tone == Tone::Good);
    scene.stage.run(answer);
    match boss_read_it {
        true => Ok("The boss reads it as if nothing happened.".into()),
        false => Err("The boss cannot decrypt it, and closes the session. So a relay can \
                      always break a connection, but never change what is said."
            .into()),
    }
}
