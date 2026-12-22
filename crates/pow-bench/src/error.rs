//! Typed errors for the bench program.

use std::path::PathBuf;

use thiserror::Error;

/// What can go wrong in `pow-bench`.
#[derive(Debug, Error)]
pub(crate) enum BenchError {
    /// Wrong command line.
    #[error(
        "usage: pow-bench run | load | host-id | baseline <criterion-dir> <load-before.json> | gate <baseline.json> <criterion-dir> <load-before.json> [max-regress-pct]"
    )]
    Usage,
    /// A file could not be read.
    #[error("{path}: {kind:?}")]
    Read {
        /// The file.
        path: PathBuf,
        /// The failure kind.
        kind: std::io::ErrorKind,
    },
    /// Output could not be written.
    #[error("write failed: {0:?}")]
    Write(std::io::ErrorKind),
    /// JSON could not be produced or parsed.
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    /// The input holds no usable criterion estimates.
    #[error("no criterion estimate for {0}")]
    NoEstimate(String),
    /// A number argument is not a number.
    #[error("not a number: {0}")]
    NotANumber(String),
    /// The load sample is missing a field, so it is not evidence.
    #[error("host load sample is missing {0}; is `ak host status` available?")]
    LoadSample(&'static str),
    /// The baseline belongs to another host.
    #[error(
        "baseline is for host '{baseline}' but this host is '{this}'; set NSO_POW_HOST_ID or create one with scripts/bench-gate.sh --update"
    )]
    HostMismatch {
        /// Host named in the baseline.
        baseline: String,
        /// This host.
        this: String,
    },
    /// A verify bench regressed.
    #[error("verify regressed by {max_pct} % or more against the baseline of {host}")]
    Regressed {
        /// The threshold in percent.
        max_pct: f64,
        /// The host.
        host: String,
    },
    /// The bench setup itself failed.
    #[error("setup: {0}")]
    Setup(String),
}
