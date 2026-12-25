//! GQ1 (Guillou-Quisquater) signatures: prove that you hold an RSA signature, without showing it.
//!
//! An RSA signature `sig` over a text satisfies
//!
//! ```text
//! sig^e = G  (mod n)        G = the padded hash of the text, which anyone can compute
//! ```
//!
//! Only CCP can make `sig`. We want to show that we have it, but whoever sees it could reuse it. So:
//!
//! ```text
//! Q = 1 / sig               our secret
//! pick a random r
//! W = r^e                   the commitment
//! R = hash(W, message)      the challenge: a number nobody can choose
//! S = r * Q^R               the answer: useless without knowing r
//! ```
//!
//! The proof is `(R, S)`. The verifier recomputes the commitment, because the `sig` parts cancel out:
//!
//! ```text
//! S^e * G^R = r^e * (1/sig)^(e*R) * sig^(e*R) = r^e = W
//! ```
//!
//! and then checks that `R = hash(W, message)`. The message is covered by that hash, so the proof is
//! valid for that message only. We put "this session, this role" in there.
//!
//! One round lets a cheater through with a chance of 1 in 65536, so 16 rounds are done at once.
//!
//! This is byte-compatible with `GQ256` in OpenPubkey v0.30.1.
//!
//! NOTE: `num-bigint` does not run in constant time. That is fine for a proof of concept. A real
//! client should use a constant-time library for everything that touches `sig`, `Q` or `r`.

use crate::keys::RsaKey;
use num_bigint::BigUint;
use rand_core::CryptoRngCore;
use sha2::{Digest, Sha256};
use sha3::{
    digest::{ExtendableOutput, Update, XofReader},
    Shake256,
};

/// How sure the verifier wants to be: a cheater has a chance of 1 in 2^256.
const SECURITY_BITS: u64 = 256;

/// Prove that we hold `signature`, CCP's signature over `signed_text`. The proof covers `message`.
///
/// Returns `None` if `signature` is not a valid signature in the first place.
pub fn prove(
    key: &RsaKey,
    signed_text: &[u8],
    signature: &[u8],
    message: &[u8],
    rng: &mut dyn CryptoRngCore,
) -> Option<Vec<u8>> {
    let signature = BigUint::from_bytes_be(signature);
    if signature >= key.n || signature.modpow(&key.e, &key.n) != padded_hash(key, signed_text) {
        return None;
    }
    let q = signature.modinv(&key.n)?;

    let r: Vec<BigUint> = (0..rounds(key))
        .map(|_| random_below(&key.n, rng))
        .collect();
    let w: Vec<BigUint> = r.iter().map(|r| commitment(key, r)).collect();
    let challenges = challenges(key, &w, message);

    let mut proof = challenges.clone();
    for (r, challenge) in r.iter().zip(challenges.chunks(challenge_len(key))) {
        let s = answer(key, r, &q, &BigUint::from_bytes_be(challenge));
        proof.extend(fixed_len(key, &s));
    }
    Some(proof)
}

/// Check that whoever made `proof` holds CCP's signature over `signed_text`, and meant `message`.
pub fn verify(key: &RsaKey, signed_text: &[u8], message: &[u8], proof: &[u8]) -> bool {
    let challenges_len = rounds(key) * challenge_len(key);
    if proof.len() != challenges_len + rounds(key) * modulus_len(key) {
        return false;
    }
    let (claimed_challenges, answers) = proof.split_at(challenges_len);

    let g = padded_hash(key, signed_text);
    let mut w = Vec::new();
    for (challenge, s) in claimed_challenges
        .chunks(challenge_len(key))
        .zip(answers.chunks(modulus_len(key)))
    {
        let s = BigUint::from_bytes_be(s);
        if s == BigUint::ZERO || s >= key.n {
            return false;
        }
        w.push(recover_commitment(
            key,
            &s,
            &g,
            &BigUint::from_bytes_be(challenge),
        ));
    }

    claimed_challenges == challenges(key, &w, message)
}

/// `W = r^e`
fn commitment(key: &RsaKey, r: &BigUint) -> BigUint {
    r.modpow(&key.e, &key.n)
}

/// `S = r * Q^R`
fn answer(key: &RsaKey, r: &BigUint, q: &BigUint, challenge: &BigUint) -> BigUint {
    r * q.modpow(challenge, &key.n) % &key.n
}

/// `W = S^e * G^R`
fn recover_commitment(key: &RsaKey, s: &BigUint, g: &BigUint, challenge: &BigUint) -> BigUint {
    s.modpow(&key.e, &key.n) * g.modpow(challenge, &key.n) % &key.n
}

/// The challenges of all rounds, in one string of bytes.
fn challenges(key: &RsaKey, commitments: &[BigUint], message: &[u8]) -> Vec<u8> {
    let mut hash = Shake256::default();
    for w in commitments {
        hash.update(&fixed_len(key, w));
    }
    hash.update(message);
    let mut out = vec![0; rounds(key) * challenge_len(key)];
    hash.finalize_xof().read(&mut out);
    out
}

/// What an RS256 signature signs: the SHA-256 hash, in PKCS#1 v1.5 padding.
///
/// `00 01 ff ff ... ff 00 | "this is SHA-256" | hash`
pub fn padded_hash(key: &RsaKey, text: &[u8]) -> BigUint {
    const THIS_IS_SHA256: [u8; 19] = [
        0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01,
        0x05, 0x00, 0x04, 0x20,
    ];
    let tail = [&[0x00][..], &THIS_IS_SHA256, &Sha256::digest(text)].concat();
    let mut padded = vec![0xff; modulus_len(key)];
    padded[0] = 0x00;
    padded[1] = 0x01;
    let start = padded.len() - tail.len();
    padded[start..].copy_from_slice(&tail);
    BigUint::from_bytes_be(&padded)
}

/// Bits of certainty per round: 16 for exponent 65537.
fn bits_per_round(key: &RsaKey) -> u64 {
    key.e.bits() - 1
}

fn rounds(key: &RsaKey) -> usize {
    SECURITY_BITS.div_ceil(bits_per_round(key)) as usize
}

fn challenge_len(key: &RsaKey) -> usize {
    bits_per_round(key).div_ceil(8) as usize
}

fn modulus_len(key: &RsaKey) -> usize {
    key.n.bits().div_ceil(8) as usize
}

/// Big-endian bytes, always as long as the modulus.
fn fixed_len(key: &RsaKey, number: &BigUint) -> Vec<u8> {
    let bytes = number.to_bytes_be();
    let mut out = vec![0; modulus_len(key) - bytes.len()];
    out.extend(bytes);
    out
}

/// 16 bytes more than needed, so the remainder is as good as evenly spread.
fn random_below(n: &BigUint, rng: &mut dyn CryptoRngCore) -> BigUint {
    let mut bytes = vec![0; n.bits().div_ceil(8) as usize + 16];
    rng.fill_bytes(&mut bytes);
    BigUint::from_bytes_be(&bytes) % n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(hex: &str) -> BigUint {
        BigUint::parse_bytes(hex.as_bytes(), 16).unwrap()
    }

    /// The numbers from the ISO/IEC 14888-2:2008 standard, as also used by OpenPubkey.
    /// The standard's example uses another hash and padding, so this checks the maths only.
    #[test]
    fn iso_14888_2_test_vector() {
        let key = RsaKey {
            kid: "iso".into(),
            n: number("D37B4534B4B788AE23E1E4719A395BBFF8A98EDBDCB3992306C513AAA95E9A335221998C20CD1344CA50C59193B84437FFC1E91E5EBEF9587615875102A7E83624DA4F72CAF28D1DF429652346D6F203E17C65288790F6F6D97835216B49F5932728A967D6D36561621FF38DFC185DFA5A160962E7C8E087CE90897B16EA4EA1"),
            e: number("010000000000000000000D"),
        };
        let q = number("3BED38CEBB1219BC068774E0E2655CDEF67FE547BCF2D9FA9FE167B1E63B2F101A1483D38A8F24EDE365A3E44F4F10ADECEA7B30D042C14C162477B8184AE6CFAA78441B1FDFB0B223ABCD528B61F313D859FCF9C26FCAF9E4D9DA9BA83E9D2FDA041E8CCBF90056C31D654B546C1A7F6729A8DD8E68512F39E3B6F07959CE61");
        let g = number("3E641A22D0D0747D4ACC71884D3DFF2B2ADFDC1703B5A74EFD8333AB8C4377BB2A9B48E707F73409ABFBCD2DED69F52B16A145CE062FE6BD712C1952110DFB2316C5F3F321922ED375A4DEB8C41FA79BCAD86B0EA0D8FF02C9D0D5911BFF1E87DBCF073F71F18C08EB944AE84883A1E13FB1DEA123B5B1EFEA2A92635BD5D88F");
        let r = number("487CDB0041BEED0323FDD3DEC8542584FA0E6CB990FAD5878DB34E9BEDDC95B65D22790C108E218407ED7F7D686657BAB5A28EF81C2E24985B56E37D9934E195A38A835CC02CEE8EBA2F56C87663E332976F5A3720DACA120BCD3DF0AEF6FD78582EBFCEE6D05E06172A871EAB0E8F5FC22DDB600F541B87CF8E147358374406");
        let challenge = number("99394F1D15924C0374CF");
        let s = number("80C7274CD9F232903A6423D9327156F69743EAEF03E1EFEDFDA8474C97F6570D9EF53C6CE2AE2BA68D01FFF9AA82068214BCD775B95CC297DDC38A63741AB3166B58275E0FB728D26DB18A2C3F14B621CF3863F8648B3149FE896348BE73D37E2F06E6E26C84C044984C09C658300B58EC2383E3B0A1F1390D62B772A69F37B5");

        assert_eq!(answer(&key, &r, &q, &challenge), s);
        assert_eq!(
            recover_commitment(&key, &s, &g, &challenge),
            commitment(&key, &r)
        );
    }
}
