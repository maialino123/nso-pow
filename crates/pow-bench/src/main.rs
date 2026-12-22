//! Bench program for `nso-pow`: verify latency per outcome class, BLAKE3 solve
//! rate, and the comparison used by the bench gate. Never a library dependency.
//!
//! Commands:
//!
//! * `pow-bench run` prints one JSON document: host, CPU, OS, toolchain, build
//!   profile, command, host-load samples before and after, verify p50 / p99 per
//!   outcome class and the honest single-hash solve rate per thread.
//! * `pow-bench baseline <criterion-dir>` prints the baseline JSON built from
//!   criterion's `estimates.json` files.
//! * `pow-bench gate <baseline.json> <criterion-dir> [max-regress-pct]` exits
//!   non-zero when a `verify/*` median regressed by `max-regress-pct` (default
//!   10) or more against the baseline of the same named host.

#![forbid(unsafe_code)]

mod env;
mod gate;
mod measure;

use std::io::Write as _;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let result = match args.get(1).map(String::as_str) {
        Some("run") => measure::run(&args),
        Some("baseline") => gate::baseline(&args),
        Some("gate") => gate::gate(&args),
        _ => Err("usage: pow-bench run | baseline <criterion-dir> | gate <baseline.json> <criterion-dir> [max-regress-pct]".to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            let _ = writeln!(std::io::stderr().lock(), "pow-bench: {message}");
            ExitCode::FAILURE
        }
    }
}
