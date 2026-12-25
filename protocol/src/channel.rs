//! Encrypted messages between the boss and one member.
//!
//! ChaCha20-Poly1305, with one key per direction. Messages are numbered 0, 1, 2, ... and the number
//! goes into the encryption, but is not sent: the receiver knows which number comes next. So a
//! message that is repeated, skipped, reordered or changed cannot be decrypted. The channel is then
//! closed for good.

use crate::{encoding::lp, proof::Role, wire::Inner};
use chacha20poly1305::{aead::Aead, ChaCha20Poly1305, KeyInit};

/// The two keys of a session, both known to both sides.
#[derive(Clone)]
pub struct Keys {
    pub boss_to_member: [u8; 32],
    pub member_to_boss: [u8; 32],
}

pub struct Channel {
    sending: Direction,
    receiving: Direction,
}

struct Direction {
    cipher: ChaCha20Poly1305,
    /// The number of the next message. `None`: closed.
    next: Option<u64>,
}

#[derive(Debug, PartialEq)]
pub struct CannotOpen;

impl Channel {
    pub fn new(keys: &Keys, my_role: Role) -> Channel {
        let (sending, receiving) = match my_role {
            Role::Boss => (&keys.boss_to_member, &keys.member_to_boss),
            Role::Member => (&keys.member_to_boss, &keys.boss_to_member),
        };
        let direction = |key: &[u8; 32]| Direction {
            cipher: ChaCha20Poly1305::new(key.into()),
            next: Some(0),
        };
        Channel {
            sending: direction(sending),
            receiving: direction(receiving),
        }
    }

    pub fn seal(&mut self, inner: &Inner) -> Vec<u8> {
        let number = self.sending.next.expect("sending never fails");
        self.sending.next = Some(number + 1);
        let encrypted = self
            .sending
            .cipher
            .encrypt(&nonce(number), pad(inner).as_slice());
        encrypted.expect("only fails above 256 GB")
    }

    pub fn open(&mut self, sealed: &[u8]) -> Result<Inner, CannotOpen> {
        // take() closes the channel, unless we get to the end.
        let number = self.receiving.next.take().ok_or(CannotOpen)?;
        let padded = self.receiving.cipher.decrypt(&nonce(number), sealed);
        let inner = unpad(&padded.map_err(|_| CannotOpen)?).ok_or(CannotOpen)?;
        self.receiving.next = Some(number + 1);
        Ok(inner)
    }
}

/// 4 zero bytes, and the message number in little-endian.
fn nonce(number: u64) -> chacha20poly1305::Nonce {
    let mut nonce = [0; 12];
    nonce[4..].copy_from_slice(&number.to_le_bytes());
    nonce.into()
}

/// Encryption does not hide how long a message is, and a proof contains the character's name. So
/// all proofs are made equally long, and texts are rounded up.
fn pad(inner: &Inner) -> Vec<u8> {
    let block = match inner {
        Inner::Proof { .. } => 8192,
        Inner::Ready | Inner::Text { .. } => 256,
    };
    let json = serde_json::to_vec(inner).expect("always possible for this type");
    let mut padded = lp(&json);
    padded.resize(padded.len().next_multiple_of(block), 0);
    padded
}

fn unpad(padded: &[u8]) -> Option<Inner> {
    let (len, rest) = padded.split_first_chunk::<4>()?;
    let json = rest.get(..u32::from_be_bytes(*len) as usize)?;
    serde_json::from_slice(json).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> (Channel, Channel) {
        let keys = Keys {
            boss_to_member: [1; 32],
            member_to_boss: [2; 32],
        };
        (
            Channel::new(&keys, Role::Boss),
            Channel::new(&keys, Role::Member),
        )
    }

    fn text(text: &str) -> Inner {
        Inner::Text { text: text.into() }
    }

    #[test]
    fn both_directions_work() {
        let (mut boss, mut member) = pair();
        for i in 0..3 {
            let message = text(&format!("message {i}"));
            assert_eq!(member.open(&boss.seal(&message)), Ok(message.clone()));
            assert_eq!(boss.open(&member.seal(&message)), Ok(message));
        }
    }

    #[test]
    fn repeated_skipped_changed_or_reflected_closes_the_channel() {
        for attack in ["repeated", "skipped", "changed", "reflected"] {
            let (mut boss, mut member) = pair();
            let first = boss.seal(&text("1"));
            let second = boss.seal(&text("2"));
            let third = boss.seal(&text("3"));
            member.open(&first).unwrap();

            let bad = match attack {
                "repeated" => first,
                "skipped" => third,
                "changed" => [&[second[0] ^ 1], &second[1..]].concat(),
                _ => member.seal(&text("from the member itself")),
            };
            assert_eq!(member.open(&bad), Err(CannotOpen));
            // Closed for good: not even the right message is accepted now.
            assert_eq!(member.open(&second), Err(CannotOpen));
        }
    }

    #[test]
    fn the_length_does_not_give_the_name_away() {
        let proof = |len| {
            pair()
                .0
                .seal(&Inner::Proof {
                    proof: "x".repeat(len),
                })
                .len()
        };
        assert_eq!(proof(6000), proof(7000));
    }
}
