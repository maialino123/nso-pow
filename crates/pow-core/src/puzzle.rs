//! The BLAKE3 puzzle hash and target test of `pow-v1` section 5.

use crate::{CHALLENGE_LEN, Challenge, Difficulty, Nonce, SOLUTION_LEN};

/// Puzzle hash input length: the 50 challenge bytes then the 8 nonce bytes.
/// It fits one 64-byte BLAKE3 block.
pub const PUZZLE_INPUT_LEN: usize = CHALLENGE_LEN + SOLUTION_LEN;

/// Unkeyed BLAKE3 of a full puzzle input (challenge bytes followed by the
/// big-endian nonce). A solver keeps one buffer and rewrites the nonce.
#[must_use]
pub fn hash_input(input: &[u8; PUZZLE_INPUT_LEN]) -> [u8; 32] {
    *blake3::hash(input).as_bytes()
}

/// The puzzle hash of `challenge` and `nonce`.
#[must_use]
pub fn digest(challenge: &Challenge, nonce: Nonce) -> [u8; 32] {
    let mut input = [0u8; PUZZLE_INPUT_LEN];
    input[..CHALLENGE_LEN].copy_from_slice(challenge.as_bytes());
    input[CHALLENGE_LEN..].copy_from_slice(&nonce.get().to_be_bytes());
    hash_input(&input)
}

/// Whether the first `bits` bits of `digest`, from the most significant bit of
/// byte 0, are all zero.
#[must_use]
pub fn meets_target(digest: &[u8; 32], bits: Difficulty) -> bool {
    let mut remaining = u32::from(bits.get());
    for &byte in digest {
        if remaining == 0 {
            return true;
        }
        if remaining < 8 {
            return byte.leading_zeros() >= remaining;
        }
        if byte != 0 {
            return false;
        }
        remaining -= 8;
    }
    remaining == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_leading_zero_bits(zero_bits: usize) -> [u8; 32] {
        let mut d = [0xFFu8; 32];
        for bit in 0..zero_bits {
            d[bit / 8] &= !(0x80 >> (bit % 8));
        }
        d
    }

    #[test]
    fn target_counts_leading_zero_bits_exactly() {
        for zeros in 0..=255usize {
            let d = with_leading_zero_bits(zeros);
            for bits in 0..=255u8 {
                let want = usize::from(bits) <= zeros;
                assert_eq!(
                    meets_target(&d, Difficulty::new(bits)),
                    want,
                    "{zeros} zero bits vs target {bits}"
                );
            }
        }
    }

    #[test]
    fn zero_bits_is_always_met() {
        assert!(meets_target(&[0xFF; 32], Difficulty::new(0)));
    }
}
