//! The code others join a board with.

use crate::file::sum;
use crate::together::wire::VERSION;
use iroh::{EndpointId, SecretKey};
use rune_base64::URL_SAFE_NO_PAD;

/// What the one with the board gives to others: who to look for, and what to say there.
#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub(super) host: EndpointId,
    pub(super) secret: [u8; 16],
}

pub(super) const MARK: &str = "mugen-";

impl Code {
    pub fn words(&self) -> String {
        let mut bytes = vec![VERSION as u8];
        bytes.extend(self.host.as_bytes());
        bytes.extend(self.secret);
        bytes.extend((sum(&bytes) as u32).to_le_bytes());
        format!("{MARK}{}", URL_SAFE_NO_PAD.encode(&bytes))
    }

    /// `None` if it is not all of a code, or was changed on the way.
    pub fn read(words: &str) -> Option<Self> {
        // Some programs break long words when they pass them on.
        let words: String = words.chars().filter(|c| !c.is_whitespace()).collect();
        let bytes = URL_SAFE_NO_PAD.decode(words.strip_prefix(MARK)?).ok()?;
        let (rest, check) = bytes.split_last_chunk()?;
        let (host, secret) = rest.get(1..)?.split_first_chunk()?;
        if u32::from_le_bytes(*check) != sum(rest) as u32 {
            return None;
        }
        Some(Self {
            host: EndpointId::from_bytes(host).ok()?,
            secret: secret.try_into().ok()?,
        })
    }
}

/// Bytes that nobody can guess, from where keys come from.
pub(super) fn secret() -> [u8; 16] {
    let bytes = SecretKey::generate().to_bytes();
    std::array::from_fn(|i| bytes[i])
}

/// Compares all of it, so the time it takes tells nothing.
pub(super) fn same(a: &[u8; 16], b: &[u8; 16]) -> bool {
    a.iter().zip(b).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}
