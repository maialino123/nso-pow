//! Input layout: now (8 bytes, big-endian) | flags (1) | challenge length (1) |
//! challenge bytes | the rest is the solution.
//!
//! flags bit 0: recompute the MAC of the challenge with the fixed test key, so
//! the fuzzer reaches the checks behind the MAC. flags bit 1: present the
//! challenge's own binding, so it reaches the target check.
#![no_main]

use libfuzzer_sys::fuzz_target;
use nso_pow::{Bind, Key, KeyId, KeyRing, Reject, UnixSecs, verify};

const KEY: [u8; 32] = [0x42; 32];

fuzz_target!(|data: &[u8]| {
    let Some((now, rest)) = data.split_first_chunk::<8>() else { return };
    let [flags, len, rest @ ..] = rest else { return };
    let len = usize::from(*len);
    if rest.len() < len {
        return;
    }
    let (challenge, solution) = rest.split_at(len);
    let mut challenge = challenge.to_vec();
    if flags & 1 != 0 && challenge.len() == 50 {
        challenge[9] = 1;
        let mac = blake3::keyed_hash(&KEY, &challenge[..34]);
        challenge[34..].copy_from_slice(&mac.as_bytes()[..16]);
    }
    let bind = if flags & 2 != 0 && challenge.len() >= 34 {
        let mut b = [0u8; 16];
        b.copy_from_slice(&challenge[18..34]);
        Bind::new(b)
    } else {
        Bind::new([0; 16])
    };
    let mut ring = KeyRing::new();
    ring.insert(KeyId::new(1), Key::new(KEY)).unwrap();
    let now = UnixSecs::new(u64::from_be_bytes(*now));
    match verify(&ring, &challenge, solution, &bind, now) {
        Ok(verified) => {
            // An accepted proof has the layout and a challenge id equal to its MAC field.
            assert_eq!(challenge.len(), 50);
            assert_eq!(solution.len(), 8);
            assert_eq!(verified.challenge_id.as_slice(), &challenge[34..]);
            assert!(now.get() <= verified.expires_at.get());
        }
        Err(reject) => assert!(Reject::ALL.contains(&reject)),
    }
});
