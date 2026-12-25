//! Everything that goes over the wire.
//!
//! There are three layers, one inside the other:
//!
//! ```text
//! ToRelay / FromRelay   between a client and the relay
//!   Frame               between the boss and a member; the relay can read this
//!     Inner             encrypted, only for the boss and that member
//! ```

use serde::{Deserialize, Serialize};

/// Names one connection to the relay. Random, and picked by the relay.
pub type Sid = String;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToRelay {
    /// Enter the room of our fleet. See [`crate::room`].
    Join { room: String },
    /// Deliver `frame` to one connection in our room, or to everyone else if `to` is empty.
    Send { to: Option<Sid>, frame: Frame },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromRelay {
    /// The first message on every connection: this is your name.
    Welcome { sid: Sid },
    /// Someone sent us something. The relay fills in `from`, the sender has no say in it.
    Deliver { from: Sid, frame: Frame },
    /// Someone in our room disconnected.
    Gone { sid: Sid },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Frame {
    /// Member to everyone: "is the boss here?"
    Hello {
        #[serde(with = "base64_bytes")]
        share: Vec<u8>,
    },
    /// Boss to member: the other half of the key exchange, and the boss's proof, encrypted.
    Reply {
        #[serde(with = "base64_bytes")]
        share: Vec<u8>,
        #[serde(with = "base64_bytes")]
        sealed: Vec<u8>,
    },
    /// Everything after that.
    Sealed {
        #[serde(with = "base64_bytes")]
        sealed: Vec<u8>,
    },
}

/// What is inside `sealed`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Inner {
    /// An identity proof. See [`crate::identity`].
    Proof { proof: String },
    /// Boss to member: you are in.
    Ready,
    /// What it was all for.
    Text { text: String },
    /// Either way: this session is over. Reconnect to try again.
    Goodbye { why: String },
}

mod base64_bytes {
    use crate::encoding::{b64, unb64};
    use serde::{de::Error, Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&b64(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        unb64(&text).ok_or_else(|| D::Error::custom("not base64url"))
    }
}
