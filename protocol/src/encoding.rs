//! Small helpers for turning things into bytes and back.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};

/// "Length-prefixed": a 4-byte big-endian length followed by the bytes.
///
/// Without the length, `"ab" | "c"` and `"a" | "bc"` would be the same bytes.
pub fn lp(bytes: &[u8]) -> Vec<u8> {
    let mut out = (bytes.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(bytes);
    out
}

/// base64url without padding, as used in JWTs.
pub fn b64(bytes: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Strict decoding: anything but the exact output of [`b64`] is refused.
pub fn unb64(text: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(text).ok()
}
