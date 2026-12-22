//! Bench program for `nso-pow`: verify latency per outcome class, BLAKE3 solve
//! rate, and the comparison used by the bench gate. Never a library dependency.
//!
//! Commands:
//!
//! * `pow-bench run` prints one JSON document: host, CPU, OS, toolchain, build
//!   profile, command, host-load samples before and after, verify p50 / p99 per
//!   outcome class and the honest single-hash solve rate per thread.
//! * `pow-bench load` prints one numeric host-load sample as JSON.
//! * `pow-bench host-id` prints the owner-neutral host label.
//! * `pow-bench baseline <criterion-dir> <load-before.json>` prints the baseline
//!   JSON built from criterion's `estimates.json` files and the load samples.
//! * `pow-bench gate <baseline.json> <criterion-dir> <load-before.json> [max-regress-pct]`
//!   prints both load samples and exits non-zero when a `verify/*` median regressed by `max-regress-pct` (default
//!   10) or more against the baseline of the same named host.

#![forbid(unsafe_code)]

mod env;
mod error;
mod gate;
mod measure;

use std::io::Write as _;
use std::process::ExitCode;

use error::BenchError;

/// Writes one line to stdout.
pub(crate) fn print_line(text: &str) -> Result<(), BenchError> {
    writeln!(std::io::stdout().lock(), "{text}").map_err(|e| BenchError::Write(e.kind()))
}

fn dispatch(args: &[String]) -> Result<(), BenchError> {
    match args.get(1).map(String::as_str) {
        Some("run") => measure::run(),
        Some("load") => print_line(&serde_json::to_string_pretty(&env::load_sample()?)?),
        Some("host-id") => print_line(&env::host_id()),
        Some("baseline") => gate::baseline(args),
        Some("gate") => gate::gate(args),
        _ => Err(BenchError::Usage),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match dispatch(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // If stderr itself cannot be written there is nowhere left to
            // report; the exit code still signals the failure.
            drop(writeln!(std::io::stderr().lock(), "pow-bench: {error}"));
            ExitCode::FAILURE
        }
    }
}
