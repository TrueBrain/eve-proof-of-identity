//! CCP's public keys, as published on https://login.eveonline.com/oauth/jwks

use crate::encoding::unb64;
use num_bigint::BigUint;
use serde::Deserialize;

#[derive(Clone, Debug)]
pub struct RsaKey {
    /// Key ID: a token's header says which key signed it.
    pub kid: String,
    /// The modulus.
    pub n: BigUint,
    /// The public exponent. CCP uses 65537.
    pub e: BigUint,
}

/// Read the RSA keys from a JWKS document.
///
/// CCP also publishes an ES256 key. GQ only works with RSA, so that one is skipped.
pub fn rsa_keys_from_jwks(jwks: &str) -> Result<Vec<RsaKey>, String> {
    #[derive(Deserialize)]
    struct Jwks {
        keys: Vec<Jwk>,
    }
    #[derive(Deserialize)]
    struct Jwk {
        kty: String,
        kid: String,
        n: Option<String>,
        e: Option<String>,
    }

    let jwks: Jwks = serde_json::from_str(jwks).map_err(|e| format!("not a key list: {e}"))?;
    let mut keys = Vec::new();
    for jwk in jwks.keys.into_iter().filter(|jwk| jwk.kty == "RSA") {
        let number = |field: Option<String>| Some(BigUint::from_bytes_be(&unb64(&field?)?));
        let (Some(n), Some(e)) = (number(jwk.n), number(jwk.e)) else {
            return Err(format!("RSA key {} is malformed", jwk.kid));
        };
        if n.bits() < 2048 || e != BigUint::from(65537u32) {
            return Err(format!(
                "RSA key {} is not a 2048+ bit key with exponent 65537",
                jwk.kid
            ));
        }
        keys.push(RsaKey { kid: jwk.kid, n, e });
    }
    if keys.is_empty() {
        return Err("the key list has no RSA key, and GQ only works with RSA".into());
    }
    Ok(keys)
}
