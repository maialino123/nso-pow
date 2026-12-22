//! The 8-byte BLAKE3 solution of `pow-v1` section 5.

use crate::{Nonce, Reject};

/// Solution length in bytes.
pub const SOLUTION_LEN: usize = 8;

/// A solution to the BLAKE3 puzzle: the nonce, big-endian on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Solution {
    nonce: Nonce,
}

impl Solution {
    /// Wraps a nonce.
    #[must_use]
    pub const fn new(nonce: Nonce) -> Self {
        Self { nonce }
    }

    /// The nonce.
    #[must_use]
    pub const fn nonce(self) -> Nonce {
        self.nonce
    }

    /// The 8 wire bytes.
    #[must_use]
    pub const fn to_bytes(self) -> [u8; SOLUTION_LEN] {
        self.nonce.get().to_be_bytes()
    }

    /// Decodes a solution.
    ///
    /// # Errors
    ///
    /// [`Reject::Malformed`] unless the input is exactly 8 bytes.
    pub fn decode(input: &[u8]) -> Result<Self, Reject> {
        let bytes = <[u8; SOLUTION_LEN]>::try_from(input).map_err(|_| Reject::Malformed)?;
        Ok(Self::new(Nonce::new(u64::from_be_bytes(bytes))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_big_endian() {
        let s = Solution::new(Nonce::new(0x0102_0304_0506_0708));
        assert_eq!(s.to_bytes(), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(Solution::decode(&s.to_bytes()), Ok(s));
    }

    #[test]
    fn wrong_length_is_malformed() {
        assert_eq!(Solution::decode(&[0; 7]), Err(Reject::Malformed));
        assert_eq!(Solution::decode(&[0; 9]), Err(Reject::Malformed));
        assert_eq!(Solution::decode(&[]), Err(Reject::Malformed));
    }
}
