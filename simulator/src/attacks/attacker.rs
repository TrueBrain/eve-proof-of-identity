//! The tools of the attacker: both sides of the handshake, by hand and without any checks.

use super::{Attempt, Scene, SECRET_ORDER};
use crate::{
    stage::{message, what_is_wrong, App, Message},
    story::{lane_of, Step, Tone},
};
use eve_proof_of_identity::{
    encoding::{b64, unb64},
    encryption::{
        channel::Channel,
        pake::{starting_point, KeyShare},
        session::{establish, Ends},
    },
    identity::{GqProofs, ProofSystem, Role, SessionId},
    messages::{Frame, Inner, Sid},
    room::Room,
};
use serde_json::Value;

/// A handshake with the boss, in which the attacker plays the member.
pub struct WithBoss {
    pub sid: Sid,
    pub session: SessionId,
    pub channel: Channel,
    pub boss_proof: String,
}

/// A handshake with a member, in which the attacker plays the boss.
pub struct WithMember {
    pub sid: Sid,
    pub channel: Channel,
    pub member_proof: String,
}

impl Scene<'_> {
    /// The attacker gets a message that was meant for someone else.
    pub fn intercept(&mut self, message: &Message) {
        let attacker = self.attacker_lane();
        self.stage.show(message, vec![attacker]);
    }

    /// Show a message, and hand it to the app at the other end.
    pub fn send(&mut self, message: &Message, to: &Sid) -> Vec<Message> {
        let lane = lane_of(self.stage.clients[to].character.id);
        self.stage.show(message, vec![lane]);
        self.stage.deliver(to, &message.from, &message.frame)
    }

    pub fn think(&mut self, title: &str, explain: &str) -> &mut Step {
        let attacker = self.attacker_lane();
        self.stage.story.step(&attacker, Tone::Neutral, title, explain)
    }

    // Play the member.

    /// Say hello to the boss like a member would, and read the proof that comes back.
    pub fn hello_to_boss(&mut self, boss_sid: &Sid, room: &Room) -> Result<WithBoss, String> {
        let sid = self.stage.connect(&self.attacker_lane(), room);
        let start = starting_point(&room.secret, &room.id, sid.as_bytes());
        let share = KeyShare::new(&start, &mut self.stage.dice);
        let mut hello = message::hello(sid.clone(), Frame::Hello { share: share.public.to_vec() });
        hello.title = "The attacker says hello".into();
        hello.explain = "To the boss, this looks like any other member.".into();

        let replies = self.send(&hello, boss_sid);
        let reply = replies.first().ok_or("The boss did not answer.")?;
        self.intercept(reply);
        let Frame::Reply { share: theirs, sealed } = &reply.frame else {
            return Err("The boss did not answer.".into());
        };

        let ends = Ends { member: &sid, boss: boss_sid };
        let established = establish(room, Role::Member, &share, theirs, ends);
        let (session, mut channel) = established.ok_or("The boss sent a malformed key share.")?;
        let Ok(Inner::Proof { proof }) = channel.open(sealed) else {
            let step = self.think(
                "The attacker cannot decrypt it",
                "The guess of who the boss is was wrong, so the keys are different. This gives no \
                 hint about who it is. To try another guess, the attacker has to start over.",
            );
            step.tone = Tone::Refused;
            self.stage.disconnect(&sid);
            return Err("The reply can only be read by someone who knows who the boss is.".into());
        };
        let pake = self.protections.pake;
        let step = self.think(
            "The attacker reads the boss's proof",
            "The keys match, so it can be decrypted. That shows the payload of the boss's token, \
             with the name and the character ID. It does not show CCP's signature.",
        );
        step.inside = Some(message::open_proof(&proof));
        if !pake {
            let why = "The attacker does not know who the boss is, but can read this anyway.";
            step.gap = Some(why.into());
        }
        Ok(WithBoss { sid, session, channel, boss_proof: proof })
    }

    pub fn prove_with(
        &self,
        proofs: &GqProofs,
        session: &SessionId,
        role: Role,
    ) -> Result<String, String> {
        proofs.prove(session, role, &mut self.stage.dice.clone())
    }

    /// Send a proof to the boss. Fails if the boss does not let us in.
    pub fn prove_to_boss(
        &mut self,
        boss_sid: &Sid,
        us: &mut WithBoss,
        proof: String,
    ) -> Result<(), String> {
        let sealed = us.channel.seal(&Inner::Proof { proof: proof.clone() });
        let mut message =
            message::proof(us.sid.clone(), boss_sid.clone(), Frame::Sealed { sealed }, &proof);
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
    pub fn listen_to_boss(&mut self, boss_sid: &Sid, us: &mut WithBoss) -> Attempt {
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

    // Play the boss.

    /// Answer a member's hello like the boss would. Fails if the member does not believe us.
    pub fn answer_member(
        &mut self,
        member_sid: &Sid,
        hello: &Message,
        make_proof: impl FnOnce(&SessionId) -> String,
    ) -> Result<WithMember, String> {
        let room = self.right_room();
        let sid = self.stage.connect(&self.attacker_lane(), &room);
        let start = starting_point(&room.secret, &room.id, member_sid.as_bytes());
        let share = KeyShare::new(&start, &mut self.stage.dice);
        let Frame::Hello { share: theirs } = &hello.frame else {
            unreachable!("this is a hello");
        };
        let ends = Ends { member: member_sid, boss: &sid };
        let established = establish(&room, Role::Boss, &share, theirs, ends);
        let (session, mut channel) = established.ok_or("The member sent a malformed key share.")?;

        let proof = make_proof(&session);
        let sealed = channel.seal(&Inner::Proof { proof: proof.clone() });
        let frame = Frame::Reply { share: share.public.to_vec(), sealed };
        let mut reply = message::reply(sid.clone(), member_sid.clone(), frame, &proof);
        reply.title = "The attacker answers as the boss".into();
        reply.explain =
            "With a key share of the attacker, and a proof. Will the member accept it?".into();

        let answer = self.send(&reply, member_sid);
        let message = answer.first().ok_or_else(|| self.what_stopped_it())?;
        self.intercept(message);
        let Some(Inner::Proof { proof }) = open(&mut channel, message) else {
            return Err("The member did not send a proof.".into());
        };
        Ok(WithMember { sid, channel, member_proof: proof })
    }

    /// Now that the member thinks we are the boss: read what they say.
    pub fn listen_to_member(&mut self, member_sid: &Sid, us: &mut WithMember) -> Attempt {
        let frame = Frame::Sealed { sealed: us.channel.seal(&Inner::Ready) };
        let ready = message::ready(us.sid.clone(), member_sid.clone(), frame);
        self.send(&ready, member_sid);
        let messages = self.stage.say(member_sid, "My cloak is broken");
        let message = messages.first().ok_or("The member does not say anything.")?;
        self.intercept(message);
        match open(&mut us.channel, message) {
            Some(Inner::Text { text }) => Ok(text),
            _ => Err("The attacker cannot read what the member says.".into()),
        }
    }

    /// The check that failed last.
    pub fn what_stopped_it(&self) -> String {
        let story = &self.stage.story;
        for step in story.steps.iter().rev() {
            if let Some(failed) = step.checks.iter().find(|check| !check.passed) {
                let who = story.lanes.iter().find(|lane| lane.id == step.from);
                let who = who.map_or("The other side", |lane| lane.name.as_str());
                return format!("{who} refuses the proof: it {}.", what_is_wrong(failed.check));
            }
        }
        "The other side did not accept it.".into()
    }
}

fn open(channel: &mut Channel, message: &Message) -> Option<Inner> {
    match &message.frame {
        Frame::Sealed { sealed } => channel.open(sealed).ok(),
        _ => None,
    }
}

/// Change some fields in one part of a proof (0: header, 1: payload), and leave the rest as it is.
pub fn edit(proof: &str, part: usize, changes: Value) -> String {
    let mut parts: Vec<String> = proof.split('.').map(String::from).collect();
    let json = unb64(&parts[part]).and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let mut json: Value = json.expect("a proof that was just made");
    for (field, value) in changes.as_object().expect("an object") {
        json[field] = value.clone();
    }
    parts[part] = b64(json.to_string());
    parts.join(".")
}
