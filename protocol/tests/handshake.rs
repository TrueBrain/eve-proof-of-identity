//! The boss and the member, with nothing in between. The attacks are in the simulator.

mod common;

use common::*;
use eve_proof_of_identity::{
    handshake::{Boss, Context, Event, Member, HANDSHAKE_TIMEOUT, PENDING_TIMEOUT},
    identity::GqProofs,
    messages::{Frame, Sid},
    room::Room,
};
use std::collections::BTreeSet;

const ALICE: u64 = 90_000_001;
const BOB: u64 = 90_000_002;
const MALLORY: u64 = 90_000_003;
const FLEET: u64 = 1_099_511_627_776;

struct Person {
    proofs: GqProofs,
    rng: TestRandom,
}

impl Person {
    fn new(id: u64, name: &str) -> Person {
        let token = token(&claims(id, name));
        let proofs = GqProofs { token, sso_keys: vec![jwk()], client_id: CLIENT_ID.into() };
        Person { proofs, rng: TestRandom::default() }
    }

    fn at(&mut self, now: u64) -> Context<'_> {
        Context { proofs: &self.proofs, now, rng: &mut self.rng }
    }
}

struct Both {
    alice: Person,
    bob: Person,
    boss: Boss,
    member: Member,
}

fn sids() -> (Sid, Sid) {
    ("boss-sid".into(), "member-sid".into())
}

/// Alice is the boss of a fleet with these members, and Bob, who thinks `bobs_boss` is the boss,
/// says hello.
fn start(members: &[u64], bobs_boss: u64) -> (Both, Frame) {
    let (boss_sid, member_sid) = sids();
    let mut bob = Person::new(BOB, "Bob");
    let members = members.iter().copied().collect();
    let boss = Boss::new(Room::new(FLEET, ALICE), boss_sid, members);
    let (member, hello) = Member::new(Room::new(FLEET, bobs_boss), member_sid, &mut bob.at(NOW));
    (Both { alice: Person::new(ALICE, "Alice"), bob, boss, member }, hello)
}

impl Both {
    fn boss_gets(&mut self, frame: &Frame) -> Vec<Event> {
        self.boss.receive(&sids().1, frame, &mut self.alice.at(NOW))
    }

    fn member_gets(&mut self, frame: &Frame) -> Vec<Event> {
        self.member.receive(&sids().0, frame, &mut self.bob.at(NOW))
    }

    /// Everything up to and including the boss's check of the member's proof.
    fn handshake(&mut self, hello: &Frame) -> Vec<Event> {
        let reply = sent(&self.boss_gets(hello));
        let proof = sent(&self.member_gets(&reply));
        self.boss_gets(&proof)
    }
}

/// The one frame in these events.
fn sent(events: &[Event]) -> Frame {
    let mut frames = events.iter().filter_map(|event| match event {
        Event::Send { frame, .. } => Some(frame.clone()),
        _ => None,
    });
    let frame = frames.next().expect("a frame");
    assert!(frames.next().is_none());
    frame
}

fn closed(events: &[Event]) -> Option<&str> {
    events.iter().find_map(|event| match event {
        Event::Closed { why, .. } => Some(why.as_str()),
        _ => None,
    })
}

#[test]
fn texts_go_both_ways_after_a_handshake() {
    let (mut both, hello) = start(&[ALICE, BOB], ALICE);
    assert!(both.member.say("too early").is_none());
    let events = both.handshake(&hello);
    let opened = both.member_gets(&sent(&events));
    assert!(matches!(&opened[..], [Event::Open { character, .. }] if character.id == ALICE));
    assert_eq!(both.boss.connected().map(|c| c.id).collect::<Vec<_>>(), [BOB]);

    let order = sent(&both.boss.say("Align to the gate"));
    let received = both.member_gets(&order);
    assert!(matches!(&received[..], [Event::Text { text, .. }] if text == "Align to the gate"));

    let answer = sent(&[both.member.say("Aligned").unwrap()]);
    let received = both.boss_gets(&answer);
    assert!(matches!(&received[..], [Event::Text { text, .. }] if text == "Aligned"));

    // The same message again closes the session.
    assert!(closed(&both.boss_gets(&answer)).is_some());
    assert_eq!(both.boss.connected().count(), 0);
}

#[test]
fn someone_who_just_joined_waits_for_esi() {
    let (mut both, hello) = start(&[ALICE], ALICE);
    let events = both.handshake(&hello);
    assert!(matches!(events[..], [Event::ProofChecked { .. }, Event::Pending { .. }]));
    assert!(both.boss.tick(NOW + PENDING_TIMEOUT - 1).is_empty());

    let events = both.boss.set_members(BTreeSet::from([ALICE, BOB]));
    assert!(matches!(both.member_gets(&sent(&events))[..], [Event::Open { .. }]));

    let events = both.boss.set_members(BTreeSet::from([ALICE]));
    assert_eq!(closed(&events), Some("left the fleet"));
    assert!(both.boss.say("is anyone still here?").is_empty());
}

#[test]
fn someone_who_never_joined_is_dropped() {
    let (mut both, hello) = start(&[ALICE], ALICE);
    both.handshake(&hello);
    let events = both.boss.tick(NOW + PENDING_TIMEOUT);
    assert_eq!(closed(&events), Some("not in the fleet, according to ESI"));
    // Too late now.
    assert!(both.boss.set_members(BTreeSet::from([ALICE, BOB])).is_empty());
}

#[test]
fn a_wrong_guess_of_the_boss_learns_nothing_and_is_counted() {
    let (mut both, hello) = start(&[ALICE, BOB], BOB);
    let reply = sent(&both.boss_gets(&hello));
    assert!(matches!(both.member_gets(&reply)[..], [Event::Ignored { .. }]));

    // One guess per connection.
    assert!(both.boss_gets(&hello).is_empty());
    assert!(closed(&both.boss.tick(NOW + HANDSHAKE_TIMEOUT)).is_some());
    assert_eq!(both.boss.failed_handshakes, 1);
}

#[test]
fn a_bad_reply_does_not_keep_us_from_the_real_boss() {
    let (mut both, hello) = start(&[ALICE, BOB], ALICE);
    let nonsense = Frame::Reply { share: vec![1; 32], sealed: vec![2; 100] };
    assert!(matches!(both.member_gets(&nonsense)[..], [Event::Ignored { .. }]));
    let events = both.handshake(&hello);
    assert!(matches!(both.member_gets(&sent(&events))[..], [Event::Open { .. }]));
}

/// This one knows who the boss is, so the keys match. But the proof is of another character.
#[test]
fn a_fake_boss_does_not_keep_us_from_the_real_one() {
    let (mut both, hello) = start(&[ALICE, BOB], ALICE);
    let (fake_sid, bob_sid) = (Sid::from("fake-sid"), sids().1);
    let mut mallory = Person::new(MALLORY, "Mallory");
    let mut fake = Boss::new(Room::new(FLEET, ALICE), fake_sid.clone(), BTreeSet::from([BOB]));
    let reply = sent(&fake.receive(&bob_sid, &hello, &mut mallory.at(NOW)));
    let events = both.member.receive(&fake_sid, &reply, &mut both.bob.at(NOW));
    assert!(matches!(
        events[..],
        [Event::KeysAgreed { .. }, Event::ProofChecked { .. }, Event::Ignored { .. }]
    ));

    let events = both.handshake(&hello);
    let events = both.member_gets(&sent(&events));
    assert!(matches!(&events[..], [Event::Open { character, .. }] if character.id == ALICE));
}

#[test]
fn hello_is_repeated_until_the_boss_answers() {
    let (mut both, hello) = start(&[ALICE, BOB], ALICE);
    assert_eq!(both.member.hello_again(), Some(hello.clone()));
    both.handshake(&hello);
    assert_eq!(both.member.hello_again(), None);
}

#[test]
fn leaving_after_reading_the_reply_counts_as_a_failed_handshake() {
    let (mut both, hello) = start(&[ALICE, BOB], BOB);
    both.boss_gets(&hello);
    both.boss.gone(&sids().1);
    assert_eq!(both.boss.failed_handshakes, 1);
}

#[test]
fn the_member_is_told_when_the_session_is_over() {
    // Not in the fleet in time.
    let (mut both, hello) = start(&[ALICE], ALICE);
    both.handshake(&hello);
    let events = both.boss.tick(NOW + PENDING_TIMEOUT);
    let events = both.member_gets(&sent(&events));
    assert_eq!(closed(&events), Some("not in the fleet, according to ESI"));
    assert!(both.member.is_closed());

    // Left the fleet.
    let (mut both, hello) = start(&[ALICE, BOB], ALICE);
    let events = both.handshake(&hello);
    both.member_gets(&sent(&events));
    let events = both.boss.set_members(BTreeSet::from([ALICE]));
    let events = both.member_gets(&sent(&events));
    assert_eq!(closed(&events), Some("left the fleet"));
    assert!(both.member.say("hello?").is_none());
}

#[test]
fn the_boss_is_told_when_the_member_closes() {
    let (mut both, hello) = start(&[ALICE, BOB], ALICE);
    let events = both.handshake(&hello);
    both.member_gets(&sent(&events));
    let events = both.member_gets(&Frame::Sealed { sealed: vec![0; 272] });
    assert!(closed(&both.boss_gets(&sent(&events))).is_some());
    assert_eq!(both.boss.connected().count(), 0);
}

#[test]
fn a_member_does_not_wait_forever() {
    // No answer at all.
    let (mut both, _) = start(&[ALICE, BOB], ALICE);
    assert!(both.member.tick(NOW + HANDSHAKE_TIMEOUT - 1).is_empty());
    let events = both.member.tick(NOW + HANDSHAKE_TIMEOUT);
    assert!(matches!(events[..], [Event::GaveUp { .. }]));
    assert!(both.member.is_closed());
    assert_eq!(both.member.hello_again(), None);

    // The boss is real, but then goes quiet.
    let (mut both, hello) = start(&[ALICE], ALICE);
    both.handshake(&hello);
    let deadline = NOW + HANDSHAKE_TIMEOUT + PENDING_TIMEOUT;
    assert!(both.member.tick(deadline - 1).is_empty());
    assert!(matches!(both.member.tick(deadline)[..], [Event::GaveUp { .. }]));
}

/// Who is no longer the boss should not go on giving orders. Their own app may not cooperate, so it is
/// the member who has to act.
#[test]
fn a_member_leaves_as_soon_as_the_fleet_or_its_boss_changes() {
    for changed in [Some((FLEET, BOB)), Some((FLEET + 1, ALICE)), None] {
        let (mut both, hello) = start(&[ALICE, BOB], ALICE);
        let events = both.handshake(&hello);
        both.member_gets(&sent(&events));
        assert!(both.member.esi_says(Some((FLEET, ALICE))).is_empty());
        assert!(both.member.say("still here").is_some());
        let order = sent(&both.boss.say("Jump on contact"));

        let events = both.member.esi_says(changed);
        assert!(closed(&events).is_some());
        assert!(both.member.is_closed());
        assert!(both.member.say("hello?").is_none());
        assert!(both.member_gets(&order).is_empty());
        assert!(both.member.esi_says(changed).is_empty());
    }
}

#[test]
fn a_member_who_is_not_in_yet_also_notices_the_new_boss() {
    // Nobody answered yet.
    let (mut both, _) = start(&[ALICE, BOB], ALICE);
    let events = both.member.esi_says(Some((FLEET, BOB)));
    assert!(matches!(events[..], [Event::GaveUp { .. }]));
    assert_eq!(both.member.hello_again(), None);

    // The boss has our proof, but did not let us in yet.
    let (mut both, hello) = start(&[ALICE, BOB], ALICE);
    let ready = sent(&both.handshake(&hello));
    assert!(closed(&both.member.esi_says(Some((FLEET, BOB)))).is_some());
    assert!(both.member_gets(&ready).is_empty());
    assert!(both.member.boss().is_none());
}

#[test]
fn a_boss_steps_down_when_someone_else_takes_over() {
    let (mut both, hello) = start(&[ALICE, BOB], ALICE);
    let events = both.handshake(&hello);
    both.member_gets(&sent(&events));
    assert!(both.boss.esi_says(Some((FLEET, ALICE))).is_empty());
    assert!(!both.boss.is_closed());

    let events = both.boss.esi_says(Some((FLEET, BOB)));
    let events = both.member_gets(&sent(&events));
    assert_eq!(closed(&events), Some("the fleet has another boss"));
    assert!(both.boss.is_closed());
    assert_eq!(both.boss.failed_handshakes, 0);

    // Someone who has not heard yet, on a connection that is new to us.
    let late = "late-sid".into();
    assert!(both.boss.receive(&late, &hello, &mut both.alice.at(NOW)).is_empty());
}
