#![no_main]

use libfuzzer_sys::fuzz_target;
use nso_pow::{Reject, Solution};

fuzz_target!(|data: &[u8]| {
    match Solution::decode(data) {
        Ok(solution) => assert_eq!(solution.to_bytes().as_slice(), data),
        Err(reject) => assert_eq!(reject, Reject::Malformed),
    }
});
