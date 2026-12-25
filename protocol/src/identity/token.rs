//! The token of the EVE SSO: what it signs when you log in.
//!
//! `header.payload.signature`, each in base64. Only the fields that we check are listed here.

use super::CharacterId;
use crate::encoding::unb64;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Header {
    /// How it is signed.
    pub alg: String,
    /// Which key of the EVE SSO it is signed with.
    pub kid: String,
}

/// The payload.
#[derive(Deserialize)]
pub struct Claims {
    /// The character, as `CHARACTER:EVE:<id>`.
    pub sub: String,
    /// The character's name.
    pub name: String,
    /// Who issued it: the EVE SSO.
    pub iss: String,
    /// Who it is for: our app, and "EVE Online".
    pub aud: OneOrMany,
    /// The app that the player logged in to.
    pub azp: String,
    /// Until when it is valid, in seconds since 1970.
    pub exp: u64,
}

/// `aud` is a list, but the JWT standard also allows a single string.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl Claims {
    /// The documentation of the EVE SSO shows both `CHARACTER:EVE:<id>` and `EVE:CHARACTER:<id>`.
    pub fn character_id(&self) -> Option<CharacterId> {
        let eve_last = self.sub.strip_prefix("CHARACTER:EVE:");
        let id = eve_last.or_else(|| self.sub.strip_prefix("EVE:CHARACTER:"))?;
        id.parse().ok()
    }

    pub fn is_from_the_eve_sso(&self) -> bool {
        let issuer = self.iss.trim_end_matches('/');
        issuer == "login.eveonline.com" || issuer == "https://login.eveonline.com"
    }

    pub fn is_issued_to(&self, client_id: &str) -> bool {
        let audience = match &self.aud {
            OneOrMany::One(one) => std::slice::from_ref(one),
            OneOrMany::Many(many) => many,
        };
        let is_for = |name: &str| audience.iter().any(|one| one == name);
        self.azp == client_id && is_for(client_id) && is_for("EVE Online")
    }
}

/// Read one part of a token.
pub fn decode<T: for<'a> Deserialize<'a>>(part: &str) -> Option<T> {
    serde_json::from_slice(&unb64(part)?).ok()
}
