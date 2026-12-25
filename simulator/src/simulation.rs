//! The fleet you play with on the web page.

use crate::{
    cast::Cast,
    esi::Esi,
    settings::{Settings, WeakenedProofs},
    stage::{hello, App, Stage},
    story::{lane_of, LaneRole, Tone, RELAY},
};
use eve_gq_protocol::{proof::CharacterId, wire::Sid};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub struct Simulation {
    pub cast: Cast,
    pub settings: Settings,
    pub stage: Stage,
    esi: Option<Esi>,
    relay_is_on: bool,
    /// How far our clock is ahead of the real one, because of "wait 90 seconds".
    ahead: u64,
}

type Outcome = Result<(), String>;

/// Everything you can do with the buttons on the web page.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    StartRelay,
    CreateFleet {
        boss: CharacterId,
        members: BTreeSet<CharacterId>,
    },
    SetInFleet {
        id: CharacterId,
        in_fleet: bool,
    },
    ChangeBoss {
        id: CharacterId,
    },
    Connect {
        id: CharacterId,
    },
    Disconnect {
        id: CharacterId,
    },
    Say {
        id: CharacterId,
        text: String,
    },
    Wait {
        seconds: u64,
    },
}

impl Simulation {
    pub fn new(cast: Cast, settings: Settings, now: u64) -> Simulation {
        let stage = Stage::new(now);
        Simulation {
            cast,
            settings,
            stage,
            esi: None,
            relay_is_on: false,
            ahead: 0,
        }
    }

    /// `now` is the real time, in seconds since 1970.
    pub fn act(&mut self, action: Action, now: u64) -> Outcome {
        self.stage.now = now + self.ahead;
        self.refresh_tokens()?;
        match action {
            Action::StartRelay => self.start_relay(),
            Action::CreateFleet { boss, members } => self.create_fleet(boss, members),
            Action::SetInFleet { id, in_fleet } => self.set_in_fleet(id, in_fleet),
            Action::ChangeBoss { id } => self.change_boss(id),
            Action::Connect { id } => self.connect(id),
            Action::Disconnect { id } => self.disconnect(id),
            Action::Say { id, text } => self.say(id, &text),
            Action::Wait { seconds } => self.wait(seconds),
        }
    }

    /// Tokens are valid for 20 minutes. Every app replaces its own in time.
    fn refresh_tokens(&mut self) -> Outcome {
        let ids = self
            .stage
            .clients
            .values()
            .map(|client| client.character.id);
        for id in ids.collect::<Vec<_>>() {
            let proofs = self.proofs(id)?;
            let mut clients = self.stage.clients.values_mut();
            if let Some(client) = clients.find(|client| client.character.id == id) {
                client.proofs = proofs;
            }
        }
        Ok(())
    }

    fn proofs(&self, id: CharacterId) -> Result<WeakenedProofs, String> {
        let real_time = self.stage.now - self.ahead;
        let mut proofs = WeakenedProofs::new(self.cast.proofs(id, real_time)?, &self.settings);
        proofs.clock_ahead = self.ahead;
        Ok(proofs)
    }

    pub fn start_relay(&mut self) -> Outcome {
        self.relay_is_on = true;
        if self.stage.story.lanes.is_empty() {
            self.stage.story.lane(RELAY, "Relay", LaneRole::Relay);
        }
        self.stage.story.step(
            RELAY,
            Tone::Neutral,
            "The relay starts",
            "It passes on messages between connections in the same room. It stores nothing, and \
             nobody has to trust it.",
        );
        Ok(())
    }

    pub fn create_fleet(&mut self, boss: CharacterId, members: BTreeSet<CharacterId>) -> Outcome {
        if !members.contains(&boss) {
            return Err("the boss has to be in the fleet".into());
        }
        let name = self.cast.character(boss)?.name.clone();
        // In EVE these are numbers that count up.
        let fleet_id = 1_000_000_000_000 + self.stage.now;
        self.esi = Some(Esi {
            fleet_id,
            boss,
            members,
        });
        self.arrange_lanes(boss);
        let title = format!("{name} forms a fleet");
        let explain =
            "This happens in the game. All our apps know of it is what ESI tells them. ESI \
                       is mocked here.";
        self.stage
            .story
            .step(&lane_of(boss), Tone::Neutral, &title, explain)
            .fact("fleet ID", fleet_id.to_string());
        Ok(())
    }

    /// The boss on the left, then the relay, then everyone else.
    fn arrange_lanes(&mut self, boss: CharacterId) {
        let story = &mut self.stage.story;
        story.lanes.clear();
        for character in self.cast.characters.iter().filter(|c| c.id == boss) {
            story.lane(lane_of(boss), &character.name, LaneRole::Boss);
        }
        story.lane(RELAY, "Relay", LaneRole::Relay);
        for character in self.cast.characters.iter().filter(|c| c.id != boss) {
            story.lane(lane_of(character.id), &character.name, LaneRole::Member);
        }
    }

    /// Someone joins or leaves the fleet, in the game. The apps only notice when they ask ESI.
    pub fn set_in_fleet(&mut self, id: CharacterId, in_fleet: bool) -> Outcome {
        let name = self.cast.character(id)?.name.clone();
        let esi = self.esi.as_mut().ok_or("there is no fleet yet")?;
        if id == esi.boss {
            return Err("pick another boss first".into());
        }
        let title = if in_fleet {
            esi.members.insert(id);
            format!("{name} joins the fleet")
        } else {
            esi.members.remove(&id);
            format!("{name} leaves the fleet")
        };
        let explain = "In the game. The boss's app only finds out when it asks ESI again.";
        self.stage
            .story
            .step(&lane_of(id), Tone::Neutral, &title, explain);
        Ok(())
    }

    /// Start the app of one character.
    pub fn connect(&mut self, id: CharacterId) -> Outcome {
        if !self.relay_is_on {
            return Err("start the relay first".into());
        }
        if self.sid_of(id).is_some() {
            return Err("already connected".into());
        }
        let who = self.cast.character(id)?.clone();
        let esi = self.esi.as_ref().ok_or("form a fleet first")?;
        let not_in_fleet = format!("ESI says that {} is not in a fleet", who.name);
        let (fleet_id, boss) = esi.fleet_of(id).ok_or(not_in_fleet)?;
        let room = self.settings.room(fleet_id, boss);
        let proofs = self.proofs(id)?;

        if id == boss {
            let members = self.members_according_to_boss().unwrap_or_default();
            self.stage.start_boss(&who, room, members, proofs);
            self.repeat_hellos();
        } else {
            let (_, hello) = self.stage.start_member(&who, room, proofs);
            self.stage.run([hello]);
        }
        Ok(())
    }

    pub fn disconnect(&mut self, id: CharacterId) -> Outcome {
        let sid = self.sid_of(id).ok_or("not connected")?;
        let title = format!("{} disconnects", self.cast.character(id)?.name);
        self.stage
            .story
            .step(
                &lane_of(id),
                Tone::Neutral,
                &title,
                "The relay tells the others in the room.",
            )
            .fact("status", "disconnected");
        self.stage.disconnect(&sid);
        Ok(())
    }

    pub fn say(&mut self, id: CharacterId, text: &str) -> Outcome {
        let sid = self.sid_of(id).ok_or("not connected")?;
        let messages = self.stage.say(&sid, text);
        if messages.is_empty() {
            return Err("nobody to talk to yet: finish a handshake first".into());
        }
        self.stage.run(messages);
        Ok(())
    }

    /// Someone else becomes the boss. That changes the secret, so everyone starts again.
    pub fn change_boss(&mut self, id: CharacterId) -> Outcome {
        let name = self.cast.character(id)?.name.clone();
        let esi = self.esi.as_mut().ok_or("there is no fleet yet")?;
        if !esi.members.contains(&id) {
            return Err(format!("{name} is not in the fleet"));
        }
        esi.boss = id;
        let clients: Vec<_> = self.stage.clients.iter().collect();
        let connected: Vec<_> = clients
            .iter()
            .map(|(_, client)| client.character.id)
            .collect();
        let sids: Vec<Sid> = clients.into_iter().map(|(sid, _)| sid.clone()).collect();

        self.arrange_lanes(id);
        let title = format!("{name} is the new boss");
        let explain = "Every app sees this in ESI, drops its session and starts again.";
        self.stage
            .story
            .step(&lane_of(id), Tone::Neutral, &title, explain);
        for sid in sids {
            self.stage.disconnect(&sid);
        }
        for id in connected {
            self.connect_if_in_fleet(id)?;
        }
        Ok(())
    }

    fn connect_if_in_fleet(&mut self, id: CharacterId) -> Outcome {
        let in_fleet = self.esi.as_ref().and_then(|esi| esi.fleet_of(id)).is_some();
        if in_fleet {
            self.connect(id)?;
        }
        Ok(())
    }

    /// Time passes, and every app does what it has to do every few seconds.
    pub fn wait(&mut self, seconds: u64) -> Outcome {
        self.ahead += seconds;
        self.stage.now += seconds;
        self.refresh_tokens()?;
        self.stage.story.step(
            RELAY,
            Tone::Neutral,
            &format!("{seconds} seconds pass"),
            "The boss's app asks ESI again who is in the fleet. Members who have no answer yet \
             repeat their hello, or give up and reconnect.",
        );
        let now = self.stage.now;
        let members = self.members_according_to_boss().unwrap_or_default();
        for sid in self.stage.clients.keys().cloned().collect::<Vec<_>>() {
            let Some(client) = self.stage.clients.get_mut(&sid) else {
                continue;
            };
            let events = match &mut client.app {
                App::Boss(boss) => {
                    let mut events = boss.set_members(members.clone());
                    events.extend(boss.tick(now));
                    events
                }
                App::Member(member) => member.tick(now),
            };
            let messages = self.stage.tell(&sid, events);
            self.stage.run(messages);
        }
        self.repeat_hellos();
        self.reconnect_closed()
    }

    /// Whose session is over, but who is still in the fleet, tries again.
    fn reconnect_closed(&mut self) -> Outcome {
        let clients = self.stage.clients.iter();
        let closed = clients.filter(|(_, client)| is_closed(&client.app));
        let closed: Vec<_> = closed
            .map(|(sid, client)| (sid.clone(), client.character.id))
            .collect();
        for (sid, id) in closed {
            let in_fleet = self.esi.as_ref().and_then(|esi| esi.fleet_of(id)).is_some();
            if in_fleet {
                self.stage.disconnect(&sid);
                self.connect(id)?;
            }
        }
        Ok(())
    }

    fn repeat_hellos(&mut self) {
        let clients = self.stage.clients.iter();
        let hellos = clients.filter_map(|(sid, client)| match &client.app {
            App::Member(member) => Some(hello(sid.clone(), member.hello_again()?)),
            App::Boss(_) => None,
        });
        let hellos: Vec<_> = hellos.collect();
        self.stage.run(hellos);
    }

    fn members_according_to_boss(&self) -> Option<BTreeSet<CharacterId>> {
        let esi = self.esi.as_ref()?;
        match self.settings.check_fleet {
            true => esi.fleet_members(esi.boss),
            // Switched off: everybody is welcome.
            false => Some(
                self.cast
                    .characters
                    .iter()
                    .map(|character| character.id)
                    .collect(),
            ),
        }
    }

    fn sid_of(&self, id: CharacterId) -> Option<Sid> {
        let mut clients = self.stage.clients.iter();
        let (sid, _) = clients.find(|(_, client)| client.character.id == id)?;
        Some(sid.clone())
    }

    /// Everything the web page needs to draw its buttons.
    pub fn status(&self) -> Value {
        let characters = self.cast.characters.iter().map(|character| {
            let sid = self.sid_of(character.id);
            let app = sid
                .and_then(|sid| self.stage.clients.get(&sid))
                .map(|client| &client.app);
            let esi = self.esi.as_ref();
            json!({
                "id": character.id,
                "name": character.name,
                "in_fleet": esi.is_some_and(|esi| esi.members.contains(&character.id)),
                "is_boss": esi.is_some_and(|esi| esi.boss == character.id),
                "connected": app.is_some(),
                "is_closed": app.is_some_and(is_closed),
                "can_talk": app.is_some_and(|app| match app {
                    App::Boss(boss) => boss.connected().count() > 0,
                    App::Member(member) => member.boss().is_some(),
                }),
            })
        });
        json!({
            "relay_is_on": self.relay_is_on,
            "fleet_id": self.esi.as_ref().map(|esi| esi.fleet_id),
            "characters": characters.collect::<Vec<_>>(),
        })
    }
}

fn is_closed(app: &App) -> bool {
    matches!(app, App::Member(member) if member.is_closed())
}
