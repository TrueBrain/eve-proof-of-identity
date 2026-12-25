//! OpenPubkey made this proof (see tools/openpubkey-check). Our code has to agree that it is valid.

use eve_gq_protocol::{encoding::unb64, gq, keys::RsaKey};
use num_bigint::BigUint;

#[test]
fn we_accept_a_proof_made_by_openpubkey() {
    let vector: serde_json::Value =
        serde_json::from_str(include_str!("../vectors/openpubkey.json")).unwrap();
    let key = RsaKey {
        kid: "made-by-go".into(),
        n: BigUint::from_bytes_be(&unb64(vector["n"].as_str().unwrap()).unwrap()),
        e: BigUint::from(65537u32),
    };
    let (message, proof) = vector["proof"].as_str().unwrap().rsplit_once('.').unwrap();
    let (header, payload) = message.split_once('.').unwrap();
    let header: serde_json::Value = serde_json::from_slice(&unb64(header).unwrap()).unwrap();
    let signed_text = format!("{}.{payload}", header["kid"].as_str().unwrap());
    let proof = unb64(proof).unwrap();

    assert!(gq::verify(
        &key,
        signed_text.as_bytes(),
        message.as_bytes(),
        &proof
    ));

    // And it is a proof for this message and this text only.
    assert!(!gq::verify(
        &key,
        signed_text.as_bytes(),
        b"other message",
        &proof
    ));
    assert!(!gq::verify(&key, b"other text", message.as_bytes(), &proof));
    let mut damaged = proof.clone();
    damaged[40] ^= 1;
    assert!(!gq::verify(
        &key,
        signed_text.as_bytes(),
        message.as_bytes(),
        &damaged
    ));
}
