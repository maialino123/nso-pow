#![no_main]

use libfuzzer_sys::fuzz_target;
use nso_pow::{CHALLENGE_LEN, Challenge, Reject};

fuzz_target!(|data: &[u8]| {
    match Challenge::decode(data) {
        Ok(challenge) => {
            // A decoded challenge is exactly the input and every accessor works.
            assert_eq!(data.len(), CHALLENGE_LEN);
            assert_eq!(challenge.as_bytes().as_slice(), data);
            let _ = (challenge.issued_at(), challenge.expires_at(), challenge.mac());
            let _ = (challenge.key_id(), challenge.salt(), challenge.bind());
        }
        Err(reject) => {
            assert!(matches!(reject, Reject::Malformed | Reject::UnsupportedVersion));
        }
    }
});
