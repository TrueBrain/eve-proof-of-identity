//! A stand-in for the EVE SSO, so that you can play without logging in.
//!
//! Its tokens look like the real ones, but are signed with a key of our own. The simulator trusts
//! either this key or those of the real EVE SSO, never both.

use crate::stand_ins::fake_sso_keys::PrivateKey;
use eve_proof_of_identity::{
    encoding::b64,
    identity::{gq::padded_hash, sso_keys::RsaKey, Character},
};
use num_bigint::BigUint;
use serde_json::json;

/// The key of the EVE SSO has this name. An attacker would use the same one.
const KEY_ID: &str = "JWT-Signature-Key";

/// How long tokens of the EVE SSO are valid, in seconds.
const LIFETIME: u64 = 20 * 60;

#[derive(Clone)]
pub struct FakeSso {
    pub public_key: RsaKey,
    private_exponent: BigUint,
}

impl FakeSso {
    pub fn new((modulus, private_exponent): PrivateKey) -> FakeSso {
        let number = |hex: &str| BigUint::parse_bytes(hex.as_bytes(), 16).expect("valid hex");
        FakeSso {
            public_key: RsaKey {
                kid: KEY_ID.into(),
                n: number(modulus),
                e: BigUint::from(65537u32),
            },
            private_exponent: number(private_exponent),
        }
    }

    /// An access token with only `publicData`.
    pub fn token(&self, character: &Character, client_id: &str, now: u64) -> String {
        let header = json!({ "alg": "RS256", "kid": KEY_ID, "typ": "JWT" });
        let payload = json!({
            "scp": "publicData",
            "jti": "00000000-0000-0000-0000-000000000000",
            "kid": KEY_ID,
            "sub": format!("CHARACTER:EVE:{}", character.id),
            "azp": client_id,
            "tenant": "tranquility",
            "tier": "live",
            "region": "world",
            "aud": [client_id, "EVE Online"],
            "name": character.name,
            "owner": "c2ltdWxhdGVkIG93bmVyIGhhc2g=",
            "exp": now + LIFETIME,
            "iat": now,
            "iss": "https://login.eveonline.com",
        });
        let text = format!("{}.{}", b64(header.to_string()), b64(payload.to_string()));
        format!("{text}.{}", b64(self.sign(&text)))
    }

    /// RS256: raise the padded hash to the private exponent.
    fn sign(&self, text: &str) -> Vec<u8> {
        let key = &self.public_key;
        let signature = padded_hash(key, text.as_bytes()).modpow(&self.private_exponent, &key.n);
        let bytes = signature.to_bytes_be();
        let mut out = vec![0; key.n.bits().div_ceil(8) as usize - bytes.len()];
        out.extend(bytes);
        out
    }
}
