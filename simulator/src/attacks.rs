//! "Can I break this?" Every attack on the list, carried out for real.
//!
//! The boss and the member under attack run the normal protocol code. The attacker does the
//! handshake by hand, with the same building blocks but without any of the checks. An attack only
//! counts as successful if the attacker really got something: a text they should not be able to
//! read, or a place in the fleet under a false name.

use crate::{
    cast::Cast,
    fake_sso::FakeSso,
    fake_sso_keys::FORGER,
    settings::{Settings, WeakenedProofs},
    stage::{self, App, Message, Stage},
    story::{lane_of, LaneRole, Story, Tone, ATTACKER, RELAY},
};
use eve_gq_protocol::{
    boss::PENDING_TIMEOUT,
    channel::Channel,
    encoding::{b64, unb64},
    pake::{starting_point, KeyShare},
    proof::{Character, CharacterId, Check, GqProofs, ProofSystem, Role, SessionId},
    room::Room,
    session::{establish, Ends},
    wire::{Frame, Inner, Sid},
};
use rand_core::OsRng;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// What stops an attack.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "check")]
pub enum Guard {
    /// One of the checks of the identity proof.
    Check(Check),
    /// The boss compares the character with the fleet's member list.
    Fleet,
    /// Hiding who the boss is.
    Pake,
    /// The numbered messages. There is no way to switch this off: it is how the encryption works.
    Encryption,
    /// Nothing. A known limit.
    Nothing,
}

#[derive(Serialize)]
pub struct Attack {
    pub id: &'static str,
    pub title: &'static str,
    pub story: &'static str,
    pub guard: Guard,
    #[serde(skip)]
    run: fn(&mut Scene) -> Attempt,
}

/// What the attacker got, or what stopped them.
type Attempt = Result<String, String>;

#[derive(Serialize)]
pub struct Outcome {
    pub succeeded: bool,
    pub summary: String,
    pub story: Story,
    pub leaks: Vec<String>,
}

pub const ATTACKS: &[Attack] = &[
    Attack {
        id: "1",
        title: "Relay in the middle",
        story: "A malicious relay, which already knows who the boss is, swaps the key shares for \
                its own. It does one handshake with the boss and one with the member, and passes \
                on the proofs.",
        guard: Guard::Check(Check::Session),
        run: relay_in_the_middle,
    },
    Attack {
        id: "2",
        title: "Replay an old proof",
        story: "The relay got hold of the boss's proof in an earlier session. It now shows that \
                proof to a member, to pass for the boss.",
        guard: Guard::Check(Check::Session),
        run: replay_old_proof,
    },
    Attack {
        id: "3",
        title: "Send the boss's proof back",
        story: "The attacker has no token at all. It says hello, receives the boss's proof, and \
                sends that same proof back as its own. The session is right, and so is CCP's \
                signature.",
        guard: Guard::Check(Check::Role),
        run: send_proof_back,
    },
    Attack {
        id: "4",
        title: "Edit the session in an old proof",
        story:
            "Like attack 2, but the relay first changes the session ID in the old proof to that \
                of the new session.",
        guard: Guard::Check(Check::Signature),
        run: edit_session,
    },
    Attack {
        id: "5",
        title: "Change the character in a proof",
        story: "The attacker has a real token of their own. They make a proof with it, and then \
                change the character in there to someone else.",
        guard: Guard::Check(Check::Signature),
        run: change_character,
    },
    Attack {
        id: "6",
        title: "A token from another EVE app",
        story:
            "The member also logged in to another EVE app, run by the attacker. So the attacker \
                has a token of that member, really signed by CCP, and uses it to pass for them. \
                (To make this work with real characters too, it is the boss's app here that has \
                another client ID.)",
        guard: Guard::Check(Check::ClientId),
        run: token_from_another_app,
    },
    Attack {
        id: "7",
        title: "An expired token",
        story: "A day later, the attacker finds an old token of the member in a backup.",
        guard: Guard::Check(Check::Expiry),
        run: expired_token,
    },
    Attack {
        id: "8",
        title: "Not in the fleet",
        story: "A real character, with the real app, but not in this fleet. Someone told them the \
                fleet ID and who the boss is.",
        guard: Guard::Fleet,
        run: not_in_fleet,
    },
    Attack {
        id: "9",
        title: "Pretend to be the boss",
        story: "Someone who knows the fleet answers a member's hello before the real boss does. \
                Their token is real, but it is not the boss's.",
        guard: Guard::Check(Check::Character),
        run: pretend_to_be_boss,
    },
    Attack {
        id: "10a",
        title: "Repeat a message",
        story: "The relay cannot read the messages, but it can deliver one twice.",
        guard: Guard::Encryption,
        run: repeat_message,
    },
    Attack {
        id: "10b",
        title: "Reorder messages",
        story: "The relay delivers the second message first.",
        guard: Guard::Encryption,
        run: reorder_messages,
    },
    Attack {
        id: "10c",
        title: "Change a message",
        story: "The relay flips a single bit in an encrypted message.",
        guard: Guard::Encryption,
        run: change_message,
    },
    Attack {
        id: "11",
        title: "Forge a token",
        story: "The attacker makes a token for the member, and signs it with a key of their own. \
                That key has the same name as CCP's.",
        guard: Guard::Check(Check::Signature),
        run: forge_token,
    },
    Attack {
        id: "12",
        title: "Relay fishes for the boss",
        story:
            "The boss proves who they are to anyone who says hello. A malicious relay does just \
                that, to find out who is behind the connection. It does not know who the boss is, \
                so it guesses.",
        guard: Guard::Pake,
        run: fish_for_boss,
    },
    Attack {
        id: "13",
        title: "Relay guesses the boss right",
        story: "Like attack 12, but this time the guess is right. This is a known limit: whoever \
                already knows the fleet and its boss can get this confirmed, and read the payload \
                of the boss's token.",
        guard: Guard::Nothing,
        run: guess_the_boss,
    },
];

pub fn run(id: &str, cast: &Cast, settings: &Settings, now: u64) -> Result<Outcome, String> {
    let attack = ATTACKS
        .iter()
        .find(|attack| attack.id == id)
        .ok_or("no such attack")?;
    let mut scene = Scene::new(cast, settings.clone(), now)?;
    let attempt = (attack.run)(&mut scene);

    let (lane, tone, title) = match &attempt {
        Ok(_) => (scene.attacker_lane(), Tone::Evil, "The attack works"),
        Err(_) => (scene.attacker_lane(), Tone::Good, "The attack fails"),
    };
    let summary = attempt.clone().unwrap_or_else(|stopped| stopped);
    scene.stage.story.step(&lane, tone, title, &summary);
    Ok(Outcome {
        succeeded: attempt.is_ok(),
        summary,
        leaks: scene.stage.story.leaks(cast),
        story: scene.stage.story,
    })
}

// ---------------------------------------------------------------------------------------------
// The attacks

fn relay_in_the_middle(scene: &mut Scene) -> Attempt {
    scene.evil_relay();
    let boss_sid = scene.start_boss(|_| {});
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
    let frame = Frame::Sealed {
        sealed: to_boss.channel.seal(&Inner::Text { text: text.clone() }),
    };
    let forward = stage::text(to_boss.sid.clone(), boss_sid.clone(), frame, &text);
    scene.send(&forward, &boss_sid);
    Ok(format!(
        "The relay sits in the middle and reads everything, such as “{text}”."
    ))
}

fn replay_old_proof(scene: &mut Scene) -> Attempt {
    scene.evil_relay();
    let boss_sid = scene.start_boss(|_| {});
    let recorded = scene
        .hello_to_boss(&boss_sid, &scene.right_room())?
        .boss_proof;

    let (member_sid, hello) = scene.start_member();
    scene.intercept(&hello);
    let mut to_member = scene.answer_member(&member_sid, &hello, |_| recorded)?;
    let text = scene.listen_to_member(&member_sid, &mut to_member)?;
    Ok(format!(
        "The member thinks the relay is the boss, and tells it “{text}”."
    ))
}

fn send_proof_back(scene: &mut Scene) -> Attempt {
    scene.outside_attacker();
    let boss_sid = scene.start_boss(|_| {});
    let mut to_boss = scene.hello_to_boss(&boss_sid, &scene.right_room())?;
    let proof = to_boss.boss_proof.clone();
    scene.prove_to_boss(&boss_sid, &mut to_boss, proof)?;
    scene.listen_to_boss(&boss_sid, &mut to_boss)
}

fn edit_session(scene: &mut Scene) -> Attempt {
    scene.evil_relay();
    let boss_sid = scene.start_boss(|_| {});
    let recorded = scene
        .hello_to_boss(&boss_sid, &scene.right_room())?
        .boss_proof;

    let (member_sid, hello) = scene.start_member();
    scene.intercept(&hello);
    let edit = |session: &SessionId| edit(&recorded, 0, json!({ "eve_gq_th": b64(session.0) }));
    let mut to_member = scene.answer_member(&member_sid, &hello, edit)?;
    let text = scene.listen_to_member(&member_sid, &mut to_member)?;
    Ok(format!(
        "The member thinks the relay is the boss, and tells it “{text}”."
    ))
}

fn change_character(scene: &mut Scene) -> Attempt {
    scene.outside_attacker();
    let boss_sid = scene.start_boss(|_| {});
    let mut to_boss = scene.hello_to_boss(&boss_sid, &scene.right_room())?;
    // With only two characters, the attacker has the member's token and poses as the boss.
    let target = match scene.other.id == scene.member.id {
        true => scene.boss.clone(),
        false => scene.member.clone(),
    };
    let proof = scene.prove_with(
        &scene.proofs(scene.other.id),
        &to_boss.session,
        Role::Member,
    )?;
    let sub = format!("CHARACTER:EVE:{}", target.id);
    let proof = edit(&proof, 1, json!({ "sub": sub, "name": target.name }));
    scene.prove_to_boss(&boss_sid, &mut to_boss, proof)?;
    scene.listen_to_boss(&boss_sid, &mut to_boss)
}

fn token_from_another_app(scene: &mut Scene) -> Attempt {
    scene.outside_attacker();
    let boss_sid = scene.start_boss(|boss| boss.client_id = "another-client-id".into());
    let mut to_boss = scene.hello_to_boss(&boss_sid, &scene.right_room())?;
    let token = scene.proofs(scene.member.id);
    let proof = scene.prove_with(&token, &to_boss.session, Role::Member)?;
    scene.prove_to_boss(&boss_sid, &mut to_boss, proof)?;
    scene.listen_to_boss(&boss_sid, &mut to_boss)
}

fn expired_token(scene: &mut Scene) -> Attempt {
    scene.outside_attacker();
    let old_token = scene.proofs(scene.member.id);
    scene.stage.now += 24 * 60 * 60;
    let boss_sid = scene.start_boss(|_| {});
    let mut to_boss = scene.hello_to_boss(&boss_sid, &scene.right_room())?;
    let proof = scene.prove_with(&old_token, &to_boss.session, Role::Member)?;
    scene.prove_to_boss(&boss_sid, &mut to_boss, proof)?;
    scene.listen_to_boss(&boss_sid, &mut to_boss)
}

fn not_in_fleet(scene: &mut Scene) -> Attempt {
    // This attacker uses the normal app, so there is nothing to do by hand.
    let stranger = scene.other.clone();
    scene.fleet.remove(&stranger.id);
    scene.lanes(&lane_of(stranger.id), &stranger.name);
    let boss_sid = scene.start_boss(|_| {});
    let proofs = WeakenedProofs::new(scene.proofs(stranger.id), &scene.settings);
    let (_, hello) = scene
        .stage
        .start_member(&stranger, scene.right_room(), proofs);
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
    Ok(format!(
        "{} is not in the fleet, but reads “{SECRET_ORDER}”.",
        stranger.name
    ))
}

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
    Ok(format!(
        "The member thinks the attacker is the boss, and tells them “{text}”."
    ))
}

fn repeat_message(scene: &mut Scene) -> Attempt {
    let (boss_sid, member_sid) = scene.honest_handshake();
    let mut messages = scene.stage.say(&member_sid, "Warp me out");
    let message = messages.remove(0);
    scene.send(&message, &boss_sid);
    scene.tampered(&message, &boss_sid, "The same message again")
}

fn reorder_messages(scene: &mut Scene) -> Attempt {
    let (boss_sid, member_sid) = scene.honest_handshake();
    let _first = scene.stage.say(&member_sid, "Do not warp");
    let second = scene.stage.say(&member_sid, "Never mind, warp");
    scene.tampered(
        &second[0],
        &boss_sid,
        "The second message, before the first",
    )
}

fn change_message(scene: &mut Scene) -> Attempt {
    let (boss_sid, member_sid) = scene.honest_handshake();
    let mut messages = scene.stage.say(&member_sid, "Warp me out");
    let mut message = messages.remove(0);
    if let Frame::Sealed { sealed } = &mut message.frame {
        sealed[20] ^= 1;
    }
    scene.tampered(&message, &boss_sid, "A message with one bit flipped")
}

fn forge_token(scene: &mut Scene) -> Attempt {
    scene.outside_attacker();
    let boss_sid = scene.start_boss(|_| {});
    let mut to_boss = scene.hello_to_boss(&boss_sid, &scene.right_room())?;
    let forger = FakeSso::new(FORGER);
    let client_id = scene.cast.client_id.clone();
    let forged = GqProofs {
        token: forger.token(&scene.member, &client_id, scene.stage.now),
        ccp_keys: vec![forger.public_key],
        client_id,
    };
    let proof = scene.prove_with(&forged, &to_boss.session, Role::Member)?;
    scene.prove_to_boss(&boss_sid, &mut to_boss, proof)?;
    scene.listen_to_boss(&boss_sid, &mut to_boss)
}

fn fish_for_boss(scene: &mut Scene) -> Attempt {
    scene.evil_relay();
    let boss_sid = scene.start_boss(|_| {});
    let wrong_guess = scene.settings.room(scene.fleet_id, scene.boss.id + 1);
    scene.hello_to_boss(&boss_sid, &wrong_guess)?;
    Ok(format!(
        "The relay had no idea, and now knows that the boss is {}.",
        scene.boss.name
    ))
}

fn guess_the_boss(scene: &mut Scene) -> Attempt {
    scene.evil_relay();
    let boss_sid = scene.start_boss(|_| {});
    scene.hello_to_boss(&boss_sid, &scene.right_room())?;
    Ok(format!(
        "The relay had a hunch, and now knows for sure that the boss is {}.",
        scene.boss.name
    ))
}

// ---------------------------------------------------------------------------------------------
// The tools of the attacker

const SECRET_ORDER: &str = "Jump on contact";

struct Scene<'a> {
    cast: &'a Cast,
    settings: Settings,
    stage: Stage,
    fleet_id: u64,
    fleet: BTreeSet<CharacterId>,
    boss: Character,
    /// The member under attack.
    member: Character,
    /// The attacker has the token of this character. If only two take part, this is the member.
    other: Character,
}

/// A handshake with the boss, in which the attacker plays the member.
struct WithBoss {
    sid: Sid,
    session: SessionId,
    channel: Channel,
    boss_proof: String,
}

/// A handshake with a member, in which the attacker plays the boss.
struct WithMember {
    sid: Sid,
    channel: Channel,
    member_proof: String,
}

impl Scene<'_> {
    fn new(cast: &Cast, settings: Settings, now: u64) -> Result<Scene<'_>, String> {
        let [boss, member, ..] = &cast.characters[..] else {
            return Err("this takes at least two characters".into());
        };
        let other = cast.characters.last().expect("there are at least two");
        Ok(Scene {
            cast,
            settings,
            stage: Stage::new(now),
            fleet_id: 1_000_000_000_000 + now,
            fleet: cast
                .characters
                .iter()
                .map(|character| character.id)
                .collect(),
            boss: boss.clone(),
            member: member.clone(),
            other: other.clone(),
        })
    }

    fn lanes(&mut self, attacker: &str, name: &str) {
        let relay_is_evil = attacker == RELAY;
        let story = &mut self.stage.story;
        story.lane(lane_of(self.boss.id), &self.boss.name, LaneRole::Boss);
        match relay_is_evil {
            true => story.lane(RELAY, name, LaneRole::Attacker),
            false => story.lane(RELAY, "Relay", LaneRole::Relay),
        }
        if attacker != lane_of(self.member.id) {
            story.lane(lane_of(self.member.id), &self.member.name, LaneRole::Member);
        }
        if !relay_is_evil {
            story.lane(attacker, name, LaneRole::Attacker);
        }
    }

    fn evil_relay(&mut self) {
        self.lanes(RELAY, "Malicious relay");
    }

    fn outside_attacker(&mut self) {
        self.lanes(ATTACKER, "Attacker");
    }

    fn attacker_lane(&self) -> String {
        let mut lanes = self.stage.story.lanes.iter();
        let attacker = lanes.find(|lane| lane.role == LaneRole::Attacker);
        attacker.expect("every scene has an attacker").id.clone()
    }

    /// The room, for someone who knows the fleet and its boss.
    fn right_room(&self) -> Room {
        self.settings.room(self.fleet_id, self.boss.id)
    }

    fn proofs(&self, id: CharacterId) -> GqProofs {
        self.cast
            .proofs(id, self.stage.now)
            .expect("a character that takes part")
    }

    fn start_boss(&mut self, change: impl FnOnce(&mut GqProofs)) -> Sid {
        let mut proofs = self.proofs(self.boss.id);
        change(&mut proofs);
        let proofs = WeakenedProofs::new(proofs, &self.settings);
        let members = match self.settings.check_fleet {
            true => self.fleet.clone(),
            false => self
                .cast
                .characters
                .iter()
                .map(|character| character.id)
                .collect(),
        };
        self.stage
            .start_boss(&self.boss, self.right_room(), members, proofs)
    }

    fn start_member(&mut self) -> (Sid, Message) {
        let proofs = WeakenedProofs::new(self.proofs(self.member.id), &self.settings);
        self.stage
            .start_member(&self.member, self.right_room(), proofs)
    }

    fn honest_handshake(&mut self) -> (Sid, Sid) {
        self.evil_relay();
        let boss_sid = self.start_boss(|_| {});
        let (member_sid, hello) = self.start_member();
        self.stage.run([hello]);
        (boss_sid, member_sid)
    }

    /// The attacker gets a message that was meant for someone else.
    fn intercept(&mut self, message: &Message) {
        let attacker = self.attacker_lane();
        self.stage.show(message, vec![attacker]);
    }

    /// Show a message, and hand it to the app at the other end.
    fn send(&mut self, message: &Message, to: &Sid) -> Vec<Message> {
        let lane = lane_of(self.stage.clients[to].character.id);
        self.stage.show(message, vec![lane]);
        self.stage.deliver(to, &message.from, &message.frame)
    }

    fn think(&mut self, title: &str, explain: &str) -> &mut crate::story::Step {
        let attacker = self.attacker_lane();
        self.stage.story.step(&attacker, Tone::Evil, title, explain)
    }

    /// Say hello to the boss like a member would, and read the proof that comes back.
    fn hello_to_boss(&mut self, boss_sid: &Sid, room: &Room) -> Result<WithBoss, String> {
        let sid = self.stage.connect(&self.attacker_lane(), room);
        let start = starting_point(&room.secret, &room.id, sid.as_bytes());
        let share = KeyShare::new(&start, &mut OsRng);
        let mut hello = stage::hello(
            sid.clone(),
            Frame::Hello {
                share: share.public.to_vec(),
            },
        );
        hello.title = "The attacker says hello".into();
        hello.explain = "To the boss, this looks like any other member.".into();

        let replies = self.send(&hello, boss_sid);
        let reply = replies.first().ok_or("The boss did not answer.")?;
        self.intercept(reply);
        let Frame::Reply {
            share: theirs,
            sealed,
        } = &reply.frame
        else {
            return Err("The boss did not answer.".into());
        };

        let ends = Ends {
            member: &sid,
            boss: boss_sid,
        };
        let established = establish(room, Role::Member, &share, theirs, ends);
        let (session, mut channel) = established.ok_or("The boss sent a malformed key share.")?;
        let Ok(Inner::Proof { proof }) = channel.open(sealed) else {
            self.think(
                "The attacker cannot decrypt it",
                "The guess of who the boss is was wrong, so the keys are different. This gives no \
                 hint about who it is. To try another guess, the attacker has to start over.",
            );
            self.stage.disconnect(&sid);
            return Err("The reply can only be read by someone who knows who the boss is.".into());
        };
        let step = self.think(
            "The attacker reads the boss's proof",
            "The keys match, so it can be decrypted. That shows the payload of the boss's token, \
             with the name and the character ID. It does not show CCP's signature.",
        );
        step.inside = Some(stage::open_proof(&proof));
        Ok(WithBoss {
            sid,
            session,
            channel,
            boss_proof: proof,
        })
    }

    fn prove_with(
        &self,
        proofs: &GqProofs,
        session: &SessionId,
        role: Role,
    ) -> Result<String, String> {
        proofs.prove(session, role, &mut OsRng)
    }

    /// Send a proof to the boss. Fails if the boss does not let us in.
    fn prove_to_boss(
        &mut self,
        boss_sid: &Sid,
        us: &mut WithBoss,
        proof: String,
    ) -> Result<(), String> {
        let sealed = us.channel.seal(&Inner::Proof {
            proof: proof.clone(),
        });
        let mut message = stage::proof(
            us.sid.clone(),
            boss_sid.clone(),
            Frame::Sealed { sealed },
            &proof,
        );
        message.title = "The attacker sends a proof".into();
        message.explain = "Will the boss accept it?".into();

        let answer = self.send(&message, boss_sid);
        let answer = answer.first().ok_or_else(|| self.what_stopped_it())?;
        self.intercept(answer);
        match open(&mut us.channel, answer) {
            Some(Inner::Ready) => Ok(()),
            _ => Err(self.what_stopped_it()),
        }
    }

    /// Now that the boss let us in: read what the boss tells the fleet.
    fn listen_to_boss(&mut self, boss_sid: &Sid, us: &mut WithBoss) -> Attempt {
        let App::Boss(boss) = &self.stage.clients[boss_sid].app else {
            unreachable!("this is the boss");
        };
        let mistaken_for: Vec<_> = boss.connected().map(|c| c.name.clone()).collect();
        let messages = self.stage.say(boss_sid, SECRET_ORDER);
        let message = messages.first().ok_or("The boss has nobody to talk to.")?;
        self.intercept(message);
        match open(&mut us.channel, message) {
            Some(Inner::Text { text }) => Ok(format!(
                "The boss thinks the attacker is {}, and tells them “{text}”.",
                mistaken_for.join(", ")
            )),
            _ => Err("The attacker cannot read what the boss says.".into()),
        }
    }

    /// Answer a member's hello like the boss would. Fails if the member does not believe us.
    fn answer_member(
        &mut self,
        member_sid: &Sid,
        hello: &Message,
        make_proof: impl FnOnce(&SessionId) -> String,
    ) -> Result<WithMember, String> {
        let room = self.right_room();
        let sid = self.stage.connect(&self.attacker_lane(), &room);
        let start = starting_point(&room.secret, &room.id, member_sid.as_bytes());
        let share = KeyShare::new(&start, &mut OsRng);
        let Frame::Hello { share: theirs } = &hello.frame else {
            unreachable!("this is a hello");
        };
        let ends = Ends {
            member: member_sid,
            boss: &sid,
        };
        let established = establish(&room, Role::Boss, &share, theirs, ends);
        let (session, mut channel) = established.ok_or("The member sent a malformed key share.")?;

        let proof = make_proof(&session);
        let sealed = channel.seal(&Inner::Proof {
            proof: proof.clone(),
        });
        let frame = Frame::Reply {
            share: share.public.to_vec(),
            sealed,
        };
        let mut reply = stage::reply(sid.clone(), member_sid.clone(), frame, &proof);
        reply.title = "The attacker answers as the boss".into();
        reply.explain =
            "With a key share of the attacker, and a proof. Will the member accept it?".into();

        let answer = self.send(&reply, member_sid);
        let message = answer.first().ok_or_else(|| self.what_stopped_it())?;
        self.intercept(message);
        let Some(Inner::Proof { proof }) = open(&mut channel, message) else {
            return Err("The member did not send a proof.".into());
        };
        Ok(WithMember {
            sid,
            channel,
            member_proof: proof,
        })
    }

    /// Now that the member thinks we are the boss: read what they say.
    fn listen_to_member(&mut self, member_sid: &Sid, us: &mut WithMember) -> Attempt {
        let frame = Frame::Sealed {
            sealed: us.channel.seal(&Inner::Ready),
        };
        let ready = stage::ready(us.sid.clone(), member_sid.clone(), frame);
        self.send(&ready, member_sid);
        let messages = self.stage.say(member_sid, "My cloak is broken");
        let message = messages
            .first()
            .ok_or("The member does not say anything.")?;
        self.intercept(message);
        match open(&mut us.channel, message) {
            Some(Inner::Text { text }) => Ok(text),
            _ => Err("The attacker cannot read what the member says.".into()),
        }
    }

    /// Deliver a message that the relay messed with. The attack works if the boss still reads it.
    fn tampered(&mut self, message: &Message, boss_sid: &Sid, title: &str) -> Attempt {
        let mut message = message.clone();
        message.title = title.into();
        message.explain = "The relay did this. Does the boss notice?".into();
        message.inside = None;
        self.stage.show(&message, vec![lane_of(self.boss.id)]);
        let steps = self.stage.story.steps.len();
        let answer = self.stage.deliver(boss_sid, &message.from, &message.frame);
        let boss_read_it = self.stage.story.steps[steps..]
            .iter()
            .any(|step| step.tone == Tone::Good);
        self.stage.run(answer);
        match boss_read_it {
            true => Ok("The boss reads it as if nothing happened.".into()),
            false => Err(
                "The boss cannot decrypt it, and closes the session. So a relay can \
                          always break a connection, but never change what is said."
                    .into(),
            ),
        }
    }

    /// The check that failed last.
    fn what_stopped_it(&self) -> String {
        let steps = self.stage.story.steps.iter().rev();
        let mut failed = steps.flat_map(|step| step.checks.iter().filter(|check| !check.passed));
        match failed.next() {
            Some(check) => format!("Stopped by the {:?} check: {}.", check.check, check.detail),
            None => "The other side did not accept it.".into(),
        }
    }
}

fn open(channel: &mut Channel, message: &Message) -> Option<Inner> {
    match &message.frame {
        Frame::Sealed { sealed } => channel.open(sealed).ok(),
        _ => None,
    }
}

/// Change some fields in one part of a proof (0: header, 1: payload), and leave the rest as it is.
fn edit(proof: &str, part: usize, changes: Value) -> String {
    let mut parts: Vec<String> = proof.split('.').map(String::from).collect();
    let json = unb64(&parts[part]).and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let mut json: Value = json.expect("a proof that was just made");
    for (field, value) in changes.as_object().expect("an object") {
        json[field] = value.clone();
    }
    parts[part] = b64(json.to_string());
    parts.join(".")
}
