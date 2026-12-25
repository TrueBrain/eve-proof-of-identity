//! The identity proof: "CCP says I am this character, and I am talking in this session, in this role".
//!
//! We hold an SSO token: `header.payload.signature`. Sending it would let the other side reuse it.
//! So we send `header.payload` with a GQ proof in place of the signature (see [`crate::gq`]):
//!
//! ```text
//! { "alg": "GQ256", "typ": "JWT",
//!   "kid":         "<the original header, still in base64>",
//!   "eve_gq_th":   "<this session>",
//!   "eve_gq_role": "boss" or "member" }  .  <the original payload>  .  <GQ proof>
//! ```
//!
//! The proof covers the new header, so nobody can change the session or the role.
//!
//! The rest of the protocol only knows the [`ProofSystem`] trait. If CCP stops using RSA, GQ no longer
//! works, and only [`GqProofs`] has to be replaced.

use crate::{
    encoding::{b64, unb64},
    gq,
    keys::RsaKey,
};
use rand_core::CryptoRngCore;
use serde::{Deserialize, Serialize};

/// The fingerprint of one session between one boss and one member. See [`crate::session`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SessionId(pub [u8; 32]);

pub type CharacterId = u64;

#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct Character {
    pub id: CharacterId,
    pub name: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Boss,
    Member,
}

/// What a proof has to be about, to be of any use to us.
#[derive(Clone, Copy)]
pub struct Expected {
    pub session: SessionId,
    pub role: Role,
    /// The member knows which character is the boss, so nobody else will do.
    /// The boss leaves this empty: it compares the outcome with the fleet's member list.
    pub character: Option<CharacterId>,
}

/// Makes and checks identity proofs.
pub trait ProofSystem {
    /// Prove who we are, in this session and this role.
    fn prove(
        &self,
        session: &SessionId,
        role: Role,
        rng: &mut dyn CryptoRngCore,
    ) -> Result<String, String>;

    /// Check a proof from the other side. `now` is in seconds since 1970.
    fn verify(&self, proof: &str, expected: &Expected, now: u64) -> Report;
}

/// Everything that is checked about a proof. *All* of these have to pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    /// It can be read, and is about a token that CCP signs with RSA.
    Format,
    /// The GQ proof holds, against a key that CCP itself published.
    Signature,
    /// It was made for this session. Stops replay and a relay in the middle.
    Session,
    /// It was made for this role. Stops sending our own proof back to us.
    Role,
    /// The token comes from the EVE SSO.
    Issuer,
    /// The token was issued to our app. Stops other EVE apps from posing as their users.
    ClientId,
    /// The token is still valid.
    Expiry,
    /// It is the character we expect. Stops members from posing as the boss.
    Character,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckResult {
    pub check: Check,
    pub passed: bool,
    pub detail: String,
}

/// The outcome of checking a proof, with a line for every check, so a user can be told what is wrong.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    /// Who the proof *claims* to be from. Use [`Report::accepted`] to act on it.
    pub claimed: Option<Character>,
    pub checks: Vec<CheckResult>,
}

impl Report {
    /// The proven character, but only if every single check passed.
    pub fn accepted(&self) -> Option<&Character> {
        let all_passed = self.checks.iter().all(|check| check.passed);
        self.claimed.as_ref().filter(|_| all_passed)
    }

    fn unreadable(why: &str) -> Report {
        let detail = why.to_string();
        Report {
            claimed: None,
            checks: vec![CheckResult {
                check: Check::Format,
                passed: false,
                detail,
            }],
        }
    }
}

/// How far clocks may be apart, in seconds.
const CLOCK_SLACK: u64 = 60;

/// Identity proofs with GQ, over an EVE SSO token.
pub struct GqProofs {
    /// Our own access token, including the signature. The signature is never part of a proof.
    pub token: String,
    /// CCP's keys, fetched directly from CCP.
    pub ccp_keys: Vec<RsaKey>,
    /// The client ID of our app.
    pub client_id: String,
}

#[derive(Serialize, Deserialize)]
struct ProofHeader {
    alg: String,
    typ: String,
    kid: String,
    eve_gq_th: String,
    eve_gq_role: Role,
}

#[derive(Deserialize)]
struct TokenHeader {
    alg: String,
    kid: String,
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    name: String,
    iss: String,
    aud: OneOrMany,
    azp: String,
    exp: u64,
}

/// `aud` is a list, but the JWT standard also allows a single string.
#[derive(Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl ProofSystem for GqProofs {
    fn prove(
        &self,
        session: &SessionId,
        role: Role,
        rng: &mut dyn CryptoRngCore,
    ) -> Result<String, String> {
        let (signed_text, signature) = self
            .token
            .rsplit_once('.')
            .ok_or("our token is not a JWT")?;
        let (header, payload) = signed_text
            .split_once('.')
            .ok_or("our token is not a JWT")?;
        let signature = unb64(signature).ok_or("our token has a malformed signature")?;
        let key = self.key_for(header)?;

        let proof_header = ProofHeader {
            alg: "GQ256".into(),
            typ: "JWT".into(),
            kid: header.into(),
            eve_gq_th: b64(session.0),
            eve_gq_role: role,
        };
        let proof_header = serde_json::to_string(&proof_header).map_err(|e| e.to_string())?;
        let message = format!("{}.{payload}", b64(proof_header));

        let proof = gq::prove(
            key,
            signed_text.as_bytes(),
            &signature,
            message.as_bytes(),
            rng,
        )
        .ok_or("our token is not signed by CCP")?;
        Ok(format!("{message}.{}", b64(proof)))
    }

    fn verify(&self, proof: &str, expected: &Expected, now: u64) -> Report {
        // Take it apart. Nothing in here can be trusted yet.
        let parts: Vec<&str> = proof.split('.').collect();
        let [header_b64, payload_b64, gq_b64] = parts[..] else {
            return Report::unreadable("not three parts separated by dots");
        };
        let Some(header) = decode_json::<ProofHeader>(header_b64) else {
            return Report::unreadable("the header is malformed");
        };
        let Some(claims) = decode_json::<Claims>(payload_b64) else {
            return Report::unreadable("the payload is malformed");
        };
        let Some(gq_proof) = unb64(gq_b64) else {
            return Report::unreadable("the GQ proof is not base64");
        };
        let Some(character_id) = character_id(&claims.sub) else {
            return Report::unreadable("the token is not about a character");
        };
        if header.alg != "GQ256" {
            return Report::unreadable("not a GQ256 proof");
        }
        let key = match self.key_for(&header.kid) {
            Ok(key) => key,
            Err(why) => return Report::unreadable(&why),
        };

        // The text that CCP signed is the original header with the payload. The text that the proof
        // covers is the new header with the payload.
        let signed_text = format!("{}.{payload_b64}", header.kid);
        let message = format!("{header_b64}.{payload_b64}");
        let gq_holds = gq::verify(key, signed_text.as_bytes(), message.as_bytes(), &gq_proof);

        let session = b64(expected.session.0);
        let issuer = claims.iss.trim_end_matches('/');
        let audience = match &claims.aud {
            OneOrMany::One(one) => std::slice::from_ref(one),
            OneOrMany::Many(many) => many,
        };
        let issued_to_us = claims.azp == self.client_id
            && audience.contains(&self.client_id)
            && audience.iter().any(|a| a == "EVE Online");

        let mut checks = vec![
            line(
                Check::Format,
                true,
                "a GQ256 proof over an RS256 token".into(),
            ),
            line(
                Check::Signature,
                gq_holds,
                match gq_holds {
                    true => "the sender holds CCP's signature over this token".into(),
                    false => {
                        "the sender does not hold CCP's signature, or changed something".into()
                    }
                },
            ),
            line(
                Check::Session,
                header.eve_gq_th == session,
                format!("made for session {}, this is {session}", header.eve_gq_th),
            ),
            line(
                Check::Role,
                header.eve_gq_role == expected.role,
                format!(
                    "made as {:?}, expected {:?}",
                    header.eve_gq_role, expected.role
                ),
            ),
            line(
                Check::Issuer,
                issuer == "login.eveonline.com" || issuer == "https://login.eveonline.com",
                format!("issued by {}", claims.iss),
            ),
            line(
                Check::ClientId,
                issued_to_us,
                format!("issued to app {}, we are {}", claims.azp, self.client_id),
            ),
            line(
                Check::Expiry,
                claims.exp.saturating_add(CLOCK_SLACK) > now,
                match claims.exp.checked_sub(now) {
                    Some(left) => format!("valid for another {left} seconds"),
                    None => format!("expired {} seconds ago", now - claims.exp),
                },
            ),
        ];
        if let Some(wanted) = expected.character {
            checks.push(line(
                Check::Character,
                character_id == wanted,
                format!("character {character_id}, expected {wanted}"),
            ));
        }

        let claimed = Some(Character {
            id: character_id,
            name: claims.name,
        });
        Report { claimed, checks }
    }
}

impl GqProofs {
    /// The CCP key that a token's header (in base64) refers to. Insists on RS256.
    fn key_for(&self, token_header: &str) -> Result<&RsaKey, String> {
        let header: TokenHeader =
            decode_json(token_header).ok_or("the token's header is malformed")?;
        if header.alg != "RS256" {
            return Err(format!(
                "the token is signed with {}, GQ needs RS256",
                header.alg
            ));
        }
        let key = self.ccp_keys.iter().find(|key| key.kid == header.kid);
        key.ok_or(format!("CCP has no key named {}", header.kid))
    }
}

fn line(check: Check, passed: bool, detail: String) -> CheckResult {
    CheckResult {
        check,
        passed,
        detail,
    }
}

fn decode_json<T: for<'a> Deserialize<'a>>(b64: &str) -> Option<T> {
    serde_json::from_slice(&unb64(b64)?).ok()
}

/// CCP's documentation shows both `CHARACTER:EVE:<id>` and `EVE:CHARACTER:<id>`.
fn character_id(sub: &str) -> Option<CharacterId> {
    let id = sub
        .strip_prefix("CHARACTER:EVE:")
        .or_else(|| sub.strip_prefix("EVE:CHARACTER:"))?;
    id.parse().ok()
}
