//! A token issuer for the tests, standing in for CCP.

#![allow(dead_code)] // not every test file uses all of it

use eve_gq_protocol::{encoding::b64, gq::padded_hash, keys::RsaKey};
use num_bigint::BigUint;
use rand_core::{CryptoRng, RngCore};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const CLIENT_ID: &str = "our-app";
pub const NOW: u64 = 1_800_000_000;

pub fn jwk() -> RsaKey {
    RsaKey {
        kid: "JWT-Signature-Key".into(),
        n: number(include_str!("test_key_n.hex")),
        e: BigUint::from(65537u32),
    }
}

fn number(hex: &str) -> BigUint {
    BigUint::parse_bytes(hex.trim().as_bytes(), 16).unwrap()
}

/// What an EVE access token looks like.
pub fn claims(character_id: u64, name: &str) -> Value {
    json!({
        "scp": "publicData",
        "jti": "00000000-0000-0000-0000-000000000000",
        "kid": "JWT-Signature-Key",
        "sub": format!("CHARACTER:EVE:{character_id}"),
        "azp": CLIENT_ID,
        "tenant": "tranquility",
        "tier": "live",
        "region": "world",
        "aud": [CLIENT_ID, "EVE Online"],
        "name": name,
        "owner": "8PmzCeTKb4VFUDrHLc/AeZXDSWM=",
        "exp": NOW + 1200,
        "iat": NOW,
        "iss": "https://login.eveonline.com"
    })
}

pub fn sign(header: Value, claims: &Value) -> String {
    let d = number(include_str!("test_key_d.hex"));
    let key = jwk();
    let text = format!("{}.{}", b64(header.to_string()), b64(claims.to_string()));
    let signature = padded_hash(&key, text.as_bytes()).modpow(&d, &key.n);
    let mut bytes = signature.to_bytes_be();
    while bytes.len() < 256 {
        bytes.insert(0, 0);
    }
    format!("{text}.{}", b64(bytes))
}

pub fn token(claims: &Value) -> String {
    sign(
        json!({"alg": "RS256", "kid": "JWT-Signature-Key", "typ": "JWT"}),
        claims,
    )
}

/// "Random" bytes that are the same on every run, and easy to reproduce in another language:
/// SHA-256(counter) for counter = 0, 1, 2, ... as 8-byte big-endian numbers, glued together.
#[derive(Default)]
pub struct TestRandom {
    counter: u64,
    left: Vec<u8>,
}

impl TestRandom {
    pub fn starting_at(counter: u64) -> TestRandom {
        TestRandom {
            counter,
            left: vec![],
        }
    }
}

impl RngCore for TestRandom {
    fn fill_bytes(&mut self, dest: &mut [u8]) {
        for byte in dest {
            if self.left.is_empty() {
                self.left = Sha256::digest(self.counter.to_be_bytes()).to_vec();
                self.counter += 1;
            }
            *byte = self.left.remove(0);
        }
    }
    fn next_u32(&mut self) -> u32 {
        rand_core::impls::next_u32_via_fill(self)
    }
    fn next_u64(&mut self) -> u64 {
        rand_core::impls::next_u64_via_fill(self)
    }
    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), rand_core::Error> {
        self.fill_bytes(dest);
        Ok(())
    }
}

impl CryptoRng for TestRandom {}
