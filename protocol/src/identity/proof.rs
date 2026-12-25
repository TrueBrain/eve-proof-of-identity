//! The identity proof: "The EVE SSO says I am this character, and I am talking in this session, in
//! this role".
//!
//! We hold an SSO token: `header.payload.signature`. Sending it would let the other side reuse it.
//! So we send `header.payload` with a GQ proof in place of the signature (see [`super::gq`]):
//!
//! ```text
//! { "alg": "GQ256", "typ": "JWT",
//!   "kid":               "<the original header, still in base64>",
//!   "eve_proof_session": "<this session>",
//!   "eve_proof_role":    "boss" or "member" }  .  <the original payload>  .  <GQ proof>
//! ```
//!
//! The proof covers the new header, so nobody can change the session or the role.

use super::{
    gq,
    sso_keys::RsaKey,
    token::{self, Claims},
    Character, Check, CheckResult, Expected, ProofSystem, Report, Role, SessionId,
};
use crate::encoding::{b64, unb64};
use rand_core::CryptoRngCore;
use serde::{Deserialize, Serialize};

/// How far clocks may be apart, in seconds.
const CLOCK_SLACK: u64 = 60;

/// Identity proofs with GQ, over an EVE SSO token.
pub struct GqProofs {
    /// Our own access token, including the signature. The signature is never part of a proof.
    pub token: String,
    /// The keys of the EVE SSO, fetched directly from there.
    pub sso_keys: Vec<RsaKey>,
    /// The client ID of our app.
    pub client_id: String,
}

#[derive(Serialize, Deserialize)]
struct ProofHeader {
    alg: String,
    typ: String,
    kid: String,
    eve_proof_session: String,
    eve_proof_role: Role,
}

/// A proof from the other side, taken apart. Nothing in here can be trusted yet.
struct ReceivedProof<'a> {
    header: ProofHeader,
    claims: Claims,
    character: Character,
    /// The text that the EVE SSO signed: the original header, and the payload.
    signed_text: String,
    /// The text that the GQ proof covers: the new header, and the payload.
    message: String,
    gq_proof: Vec<u8>,
    key: &'a RsaKey,
}

impl ProofSystem for GqProofs {
    fn prove(
        &self,
        session: &SessionId,
        role: Role,
        rng: &mut dyn CryptoRngCore,
    ) -> Result<String, String> {
        let (signed_text, signature) =
            self.token.rsplit_once('.').ok_or("our token is not a JWT")?;
        let (header, payload) = signed_text.split_once('.').ok_or("our token is not a JWT")?;
        let signature = unb64(signature).ok_or("our token has a malformed signature")?;
        let key = self.key_for(header)?;

        let proof_header = ProofHeader {
            alg: "GQ256".into(),
            typ: "JWT".into(),
            kid: header.into(),
            eve_proof_session: b64(session.0),
            eve_proof_role: role,
        };
        let proof_header = serde_json::to_string(&proof_header).map_err(|e| e.to_string())?;
        let message = format!("{}.{payload}", b64(proof_header));

        let proof = gq::prove(key, signed_text.as_bytes(), &signature, message.as_bytes(), rng)
            .ok_or("our token is not signed by the EVE SSO")?;
        Ok(format!("{message}.{}", b64(proof)))
    }

    fn verify(&self, proof: &str, expected: &Expected, now: u64) -> Report {
        match self.read(proof) {
            Ok(proof) => {
                let checks = self.check(&proof, expected, now);
                Report { claimed: Some(proof.character), checks }
            }
            Err(why) => Report::unreadable(why),
        }
    }
}

impl GqProofs {
    fn read(&self, proof: &str) -> Result<ReceivedProof<'_>, String> {
        let parts: Vec<&str> = proof.split('.').collect();
        let [header_b64, payload_b64, gq_b64] = parts[..] else {
            return Err("not three parts separated by dots".into());
        };
        let header: ProofHeader = token::decode(header_b64).ok_or("the header is malformed")?;
        let claims: Claims = token::decode(payload_b64).ok_or("the payload is malformed")?;
        let gq_proof = unb64(gq_b64).ok_or("the GQ proof is not base64")?;
        let id = claims.character_id().ok_or("the token is not about a character")?;
        if header.alg != "GQ256" {
            return Err("not a GQ256 proof".into());
        }
        Ok(ReceivedProof {
            key: self.key_for(&header.kid)?,
            character: Character { id, name: claims.name.clone() },
            signed_text: format!("{}.{payload_b64}", header.kid),
            message: format!("{header_b64}.{payload_b64}"),
            header,
            claims,
            gq_proof,
        })
    }

    fn check(&self, proof: &ReceivedProof, expected: &Expected, now: u64) -> Vec<CheckResult> {
        let ReceivedProof { header, claims, .. } = proof;
        let mut checks = Vec::new();
        let mut check =
            |check, passed, detail| checks.push(CheckResult::new(check, passed, detail));

        // Reading it would have failed otherwise.
        check(Check::Format, true, "a GQ256 proof over an RS256 token".into());

        let (signed_text, message) = (proof.signed_text.as_bytes(), proof.message.as_bytes());
        let holds = gq::verify(proof.key, signed_text, message, &proof.gq_proof);
        let detail = match holds {
            true => "the sender holds the EVE SSO's signature over this token",
            false => "the sender does not hold the EVE SSO's signature, or changed something",
        };
        check(Check::Signature, holds, detail.into());

        let (made_for, session) = (&header.eve_proof_session, b64(expected.session.0));
        let detail = format!("made for session {made_for}, this is {session}");
        check(Check::Session, *made_for == session, detail);

        let (made_as, role) = (header.eve_proof_role, expected.role);
        check(Check::Role, made_as == role, format!("made as {made_as:?}, expected {role:?}"));

        let detail = format!("issued by {}", claims.iss);
        check(Check::Issuer, claims.is_from_the_eve_sso(), detail);

        let detail = format!("issued to app {}, we are {}", claims.azp, self.client_id);
        check(Check::ClientId, claims.is_issued_to(&self.client_id), detail);

        let detail = match claims.exp.checked_sub(now) {
            Some(left) => format!("valid for another {left} seconds"),
            None => format!("expired {} seconds ago", now - claims.exp),
        };
        check(Check::Expiry, claims.exp.saturating_add(CLOCK_SLACK) > now, detail);

        if let Some(wanted) = expected.character {
            let id = proof.character.id;
            check(Check::Character, id == wanted, format!("character {id}, expected {wanted}"));
        }
        checks
    }

    /// The EVE SSO key that a token's header (in base64) refers to. Insists on RS256.
    fn key_for(&self, token_header: &str) -> Result<&RsaKey, String> {
        let header: token::Header =
            token::decode(token_header).ok_or("the token's header is malformed")?;
        if header.alg != "RS256" {
            return Err(format!("the token is signed with {}, GQ needs RS256", header.alg));
        }
        let key = self.sso_keys.iter().find(|key| key.kid == header.kid);
        key.ok_or(format!("the EVE SSO has no key named {}", header.kid))
    }
}
