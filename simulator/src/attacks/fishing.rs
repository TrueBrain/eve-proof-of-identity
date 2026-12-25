//! Find out who the boss is: for a relay that should not know.

use super::{Attack, Attempt, Group, Guard, Scene};

pub const GROUP: Group =
    Group { title: "Find out who the boss is", attacks: &[FISH_FOR_BOSS, GUESS_THE_BOSS] };

pub const FISH_FOR_BOSS: Attack = Attack {
    id: "fish-for-boss",
    title: "Relay fishes for the boss",
    story: "The boss proves who they are to anyone who says hello. A malicious relay does just \
            that, to find out who is behind the connection. It does not know who the boss is, so \
            it guesses.",
    guard: Guard::Pake,
    protection: "The boss's answer can only be decrypted by someone who knows who the boss is. A \
                 wrong guess gives no hint at all.",
    run: fish_for_boss,
};

fn fish_for_boss(scene: &mut Scene) -> Attempt {
    scene.evil_relay();
    let boss_sid = scene.start_boss();
    let wrong_guess = scene.protections.room(scene.fleet_id, scene.boss.id + 1);
    scene.hello_to_boss(&boss_sid, &wrong_guess)?;
    Ok(format!("The relay had no idea, and now knows that the boss is {}.", scene.boss.name))
}

pub const GUESS_THE_BOSS: Attack = Attack {
    id: "guess-the-boss",
    title: "Relay guesses the boss right",
    story:
        "This time the relay already has a hunch, and it is right. This is a known limit: whoever \
            already knows the fleet and its boss can get this confirmed, and read the payload of \
            the boss's token.",
    guard: Guard::Nothing,
    protection: "This is also how members recognise their boss, so it has to work. The relay now \
         knows for sure, and has seen the payload of the boss's token. It cannot pass for the \
         boss with that.",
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
