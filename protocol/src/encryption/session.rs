//! From two key shares to an encrypted channel.

use crate::{
    encoding::lp,
    encryption::{
        channel::{Channel, Keys},
        pake::KeyShare,
    },
    identity::{Role, SessionId},
    messages::Sid,
    room::Room,
};
use hkdf::Hkdf;
use sha2::{Digest, Sha256};

/// Both ends of a session, as seen by one side.
pub struct Ends<'a> {
    pub member: &'a Sid,
    pub boss: &'a Sid,
}

/// Combine our key share with theirs.
///
/// Returns `None` if their share is malformed. It does *not* notice that the secrets differ: that
/// shows when the first message cannot be decrypted.
pub fn establish(
    room: &Room,
    my_role: Role,
    mine: &KeyShare,
    theirs: &[u8],
    ends: Ends,
) -> Option<(SessionId, Channel)> {
    let theirs = theirs.try_into().ok()?;
    let agreed = mine.agree(my_role, theirs, ends.member.as_bytes())?;
    let (member_share, boss_share) = match my_role {
        Role::Member => (&mine.public, theirs),
        Role::Boss => (theirs, &mine.public),
    };
    let id = session_id(room, &ends, member_share, boss_share);
    Some((id, Channel::new(&derive_keys(&agreed, &id), my_role)))
}

/// The fingerprint of this one session. If a relay in the middle swaps a key share, the two sides
/// get different fingerprints. This is what the identity proofs are bound to.
pub fn session_id(room: &Room, ends: &Ends, member_share: &[u8], boss_share: &[u8]) -> SessionId {
    let parts = [
        b"eve-proof-of-identity/1",
        room.id.as_slice(),
        ends.member.as_bytes(),
        ends.boss.as_bytes(),
        member_share,
        boss_share,
    ];
    SessionId(Sha256::digest(parts.map(lp).concat()).into())
}

pub fn derive_keys(agreed: &[u8; 64], session: &SessionId) -> Keys {
    let mut keys = [0; 64];
    Hkdf::<Sha256>::new(Some(&session.0), agreed)
        .expand(b"eve-proof-of-identity/1 keys", &mut keys)
        .expect("64 bytes is a valid length");
    let (boss_to_member, member_to_boss) = keys.split_at(32);
    Keys {
        boss_to_member: boss_to_member.try_into().expect("32 bytes"),
        member_to_boss: member_to_boss.try_into().expect("32 bytes"),
    }
}
