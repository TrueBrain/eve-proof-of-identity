//! CPace: a key exchange that only works if both sides know the same secret.
//!
//! In a normal key exchange both sides start from the same public point `B`:
//!
//! ```text
//! member sends a*B        boss sends b*B        both compute a*b*B
//! ```
//!
//! CPace replaces `B` by a point derived from the secret. The rest is the same. If the secrets differ
//! the starting points differ, and the two sides end up with unrelated keys.
//!
//! Our secret is which character is the boss. That is not much of a secret: there are few enough
//! characters to try them all. CPace is made for that. What goes over the relay looks random and
//! gives nothing to test a guess on. An attacker has to take part in a handshake, and gets one
//! guess per handshake.
//!
//! This does NOT prove who anybody is, as everyone in the fleet knows the secret. That is what
//! [`crate::proof`] is for. This only hides the boss from those who do not already know who it is.
//!
//! Follows draft-irtf-cfrg-cpace-21, suite CPACE-RISTR255-SHA512, initiator-responder mode.

use crate::proof::Role;
use curve25519_dalek::{
    ristretto::{CompressedRistretto, RistrettoPoint},
    scalar::Scalar,
    traits::IsIdentity,
};
use rand_core::CryptoRngCore;
use sha2::{Digest, Sha512};

const DOMAIN: &[u8] = b"CPaceRistretto255";
const DOMAIN_KEY: &[u8] = b"CPaceRistretto255_ISK";
const SHA512_BLOCK: usize = 128;

/// The starting point, derived from the secret. `channel` and `session` are public.
pub fn starting_point(secret: &[u8], channel: &[u8], session: &[u8]) -> RistrettoPoint {
    // The zeroes fill up the first block of the hash, so that hashing takes equally long for
    // every secret.
    let used = lv(DOMAIN).len() + lv(secret).len() + 1;
    let zeroes = vec![0; SHA512_BLOCK.saturating_sub(used)];
    let hash = Sha512::digest(
        [
            lv(DOMAIN),
            lv(secret),
            lv(&zeroes),
            lv(channel),
            lv(session),
        ]
        .concat(),
    );
    RistrettoPoint::from_uniform_bytes(&hash.into())
}

/// One side's half of the key exchange. Made fresh for every handshake.
pub struct KeyShare {
    private: Scalar,
    /// The half that is sent to the other side.
    pub public: [u8; 32],
}

impl KeyShare {
    pub fn new(starting_point: &RistrettoPoint, rng: &mut dyn CryptoRngCore) -> KeyShare {
        let mut random = [0; 64];
        rng.fill_bytes(&mut random);
        KeyShare::from_scalar(starting_point, Scalar::from_bytes_mod_order_wide(&random))
    }

    fn from_scalar(starting_point: &RistrettoPoint, private: Scalar) -> KeyShare {
        let public = (starting_point * private).compress().to_bytes();
        KeyShare { private, public }
    }

    /// Combine our half with theirs. Equal on both sides, if they started from the same point.
    ///
    /// Returns `None` if `theirs` is not a valid point, or one that makes the outcome predictable.
    pub fn agree(&self, my_role: Role, theirs: &[u8; 32], session: &[u8]) -> Option<[u8; 64]> {
        let point = CompressedRistretto(*theirs).decompress()? * self.private;
        if point.is_identity() {
            return None;
        }
        let (member, boss) = match my_role {
            Role::Member => (&self.public, theirs),
            Role::Boss => (theirs, &self.public),
        };
        Some(session_key(
            session,
            point.compress().as_bytes(),
            (member, b""),
            (boss, b""),
        ))
    }
}

/// Hash the agreed point together with everything that was sent. The member goes first.
fn session_key(
    session: &[u8],
    point: &[u8; 32],
    (first, first_extra): (&[u8; 32], &[u8]),
    (second, second_extra): (&[u8; 32], &[u8]),
) -> [u8; 64] {
    let parts = [
        DOMAIN_KEY,
        session,
        point,
        first,
        first_extra,
        second,
        second_extra,
    ];
    Sha512::digest(parts.map(lv).concat()).into()
}

/// CPace's own way of writing a length before the bytes: 7 bits at a time, lowest first.
fn lv(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut len = bytes.len();
    while len >= 128 {
        out.push(len as u8 | 0x80);
        len >>= 7;
    }
    out.push(len as u8);
    out.extend_from_slice(bytes);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex<const N: usize>(text: &str) -> [u8; N] {
        hex::decode(text).unwrap().try_into().unwrap()
    }

    /// Appendix B.3 of draft-irtf-cfrg-cpace-21.
    #[test]
    fn test_vectors_from_the_specification() {
        let sid: [u8; 16] = unhex("7e4b4791d6a8ef019b936c79fb7f2c57");
        let start = starting_point(b"Password", b"\x0bA_initiator\x0bB_responder", &sid);
        assert_eq!(
            start.compress().to_bytes(),
            unhex("222b6b195fe84b1652badb6f6a3ae3d24341e7306967f0b8115b40d5698c7e56")
        );

        let a = "da3d23700a9e5699258aef94dc060dfda5ebb61f02a5ea77fad53f4ff0976d08";
        let b = "d2316b454718c35362d83d69df6320f38578ed5984651435e2949762d900b80d";
        let a = KeyShare::from_scalar(&start, Scalar::from_bytes_mod_order(unhex(a)));
        let b = KeyShare::from_scalar(&start, Scalar::from_bytes_mod_order(unhex(b)));
        assert_eq!(
            a.public,
            unhex("d6bac480f2c386c394efc7c47adb9925dcd2630b64f240c50f8d0eec482b9157")
        );
        assert_eq!(
            b.public,
            unhex("3ea7e0b19560d7c0b0f5734f63b955286dfa8232b5ebe63324e2d9e7433f7258")
        );

        let point = unhex("80b69a8a76457ab6a4d7f887a4bf6b55a2f80ac19c333f917a05fc9887c8b40f");
        let theirs = CompressedRistretto(b.public).decompress().unwrap();
        assert_eq!((theirs * a.private).compress().to_bytes(), point);
        assert_eq!(
            session_key(&sid, &point, (&a.public, b"ADa"), (&b.public, b"ADb")),
            unhex::<64>(
                "b69effbf61b51d56401c0f65601abe428de8206feaaf0e32198896dcae7b35cd\
                 2b38950a39dfd5d4a79164614c2984f7daa460b588c1e80c3fa2068af7900447"
            )
        );
    }

    #[test]
    fn useless_shares_are_refused() {
        let start = starting_point(b"secret", b"", b"");
        let mine = KeyShare::from_scalar(&start, Scalar::from(5u32));
        let nothing = [0; 32]; // the identity: anything times nothing is nothing
        let not_a_point = [0xff; 32];
        assert!(mine.agree(Role::Boss, &nothing, b"").is_none());
        assert!(mine.agree(Role::Boss, &not_a_point, b"").is_none());
    }
}
