//! The relay delivers to the right connections, and to nobody else.

use eve_proof_of_identity::messages::{Frame, FromRelay, Sid, ToRelay};
use eve_proof_of_identity_simulator::stand_ins::relay::Relay;

fn join(relay: &mut Relay, room: &str) -> Sid {
    let FromRelay::Welcome { sid } = relay.connect() else {
        panic!("expected a welcome");
    };
    relay.receive(&sid, ToRelay::Join { room: room.into() });
    sid
}

fn send(relay: &mut Relay, from: &Sid, to: Option<&Sid>) -> Vec<Sid> {
    let frame = Frame::Sealed { sealed: vec![1] };
    let deliveries = relay.receive(from, ToRelay::Send { to: to.cloned(), frame });
    deliveries.into_iter().map(|(sid, _)| sid).collect()
}

#[test]
fn frames_stay_in_the_room_and_go_to_the_right_connection() {
    let mut relay = Relay::default();
    let (a, b, c) = (join(&mut relay, "1"), join(&mut relay, "1"), join(&mut relay, "1"));
    let elsewhere = join(&mut relay, "2");

    assert_eq!(send(&mut relay, &a, Some(&b)), std::slice::from_ref(&b));
    assert_eq!(send(&mut relay, &a, None).len(), 2);
    assert!(send(&mut relay, &a, Some(&elsewhere)).is_empty());
    assert!(send(&mut relay, &elsewhere, None).is_empty());

    assert_eq!(relay.disconnect(&c).len(), 2);
    assert_eq!(send(&mut relay, &a, None), [b]);
}
