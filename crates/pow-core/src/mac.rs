//! The challenge MAC of `pow-v1` section 4: keyed BLAKE3, truncated.

use crate::challenge::{MAC_COVERED_LEN, MAC_LEN};
use crate::keys::Key;

/// Keyed BLAKE3 of the covered bytes, truncated to [`MAC_LEN`] bytes.
pub(crate) fn compute(key: &Key, covered: &[u8; MAC_COVERED_LEN]) -> [u8; MAC_LEN] {
    let full = blake3::keyed_hash(key.as_array(), covered);
    let mut mac = [0u8; MAC_LEN];
    mac.copy_from_slice(&full.as_bytes()[..MAC_LEN]);
    mac
}
