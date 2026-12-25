//! A channel only accepts the next message, exactly as it was sent.

use eve_proof_of_identity::{
    encryption::channel::{CannotOpen, Channel, Keys},
    identity::Role,
    messages::Inner,
};

fn pair() -> (Channel, Channel) {
    let keys = Keys { boss_to_member: [1; 32], member_to_boss: [2; 32] };
    (Channel::new(&keys, Role::Boss), Channel::new(&keys, Role::Member))
}

fn text(text: &str) -> Inner {
    Inner::Text { text: text.into() }
}

#[test]
fn both_directions_work() {
    let (mut boss, mut member) = pair();
    for i in 0..3 {
        let message = text(&format!("message {i}"));
        assert_eq!(member.open(&boss.seal(&message)), Ok(message.clone()));
        assert_eq!(boss.open(&member.seal(&message)), Ok(message));
    }
}

#[test]
fn repeated_skipped_changed_or_reflected_closes_the_channel() {
    for attack in ["repeated", "skipped", "changed", "reflected"] {
        let (mut boss, mut member) = pair();
        let first = boss.seal(&text("1"));
        let second = boss.seal(&text("2"));
        let third = boss.seal(&text("3"));
        member.open(&first).unwrap();

        let bad = match attack {
            "repeated" => first,
            "skipped" => third,
            "changed" => [&[second[0] ^ 1], &second[1..]].concat(),
            _ => member.seal(&text("from the member itself")),
        };
        assert_eq!(member.open(&bad), Err(CannotOpen));
        // Closed for good: not even the right message is accepted now.
        assert_eq!(member.open(&second), Err(CannotOpen));
    }
}

#[test]
fn the_length_does_not_give_the_name_away() {
    let proof = |len| pair().0.seal(&Inner::Proof { proof: "x".repeat(len) }).len();
    assert_eq!(proof(6000), proof(7000));
}
