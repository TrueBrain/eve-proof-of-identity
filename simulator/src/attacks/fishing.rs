//! Attacks 12 and 13: find out who the boss is.

use super::{Attack, Attempt, Guard, Scene};

pub const FISH_FOR_BOSS: Attack = Attack {
    id: "12",
    title: "Relay fishes for the boss",
    story: "The boss proves who they are to anyone who says hello. A malicious relay does just \
            that, to find out who is behind the connection. It does not know who the boss is, so \
            it guesses.",
    guard: Guard::Pake,
    run: fish_for_boss,
};

fn fish_for_boss(scene: &mut Scene) -> Attempt {
    scene.evil_relay();
    let boss_sid = scene.start_boss();
    let wrong_guess = scene.settings.room(scene.fleet_id, scene.boss.id + 1);
    scene.hello_to_boss(&boss_sid, &wrong_guess)?;
    Ok(format!("The relay had no idea, and now knows that the boss is {}.", scene.boss.name))
}

pub const GUESS_THE_BOSS: Attack = Attack {
    id: "13",
    title: "Relay guesses the boss right",
    story: "Like attack 12, but this time the guess is right. This is a known limit: whoever \
            already knows the fleet and its boss can get this confirmed, and read the payload of \
            the boss's token.",
    guard: Guard::Nothing,
    run: guess_the_boss,
};

fn guess_the_boss(scene: &mut Scene) -> Attempt {
    scene.evil_relay();
    let boss_sid = scene.start_boss();
    scene.hello_to_boss(&boss_sid, &scene.right_room())?;
    Ok(format!(
        "The relay had a hunch, and now knows for sure that the boss is {}.",
        scene.boss.name
    ))
}
