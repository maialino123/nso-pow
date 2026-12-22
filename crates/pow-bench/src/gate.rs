//! Baseline writing and the 10 % regression gate over criterion output.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::env;

const DEFAULT_MAX_REGRESS_PCT: f64 = 10.0;

fn median_ns(criterion_dir: &Path, id: &str) -> Option<f64> {
    let path: PathBuf = criterion_dir.join(id).join("new").join("estimates.json");
    let doc: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    doc["median"]["point_estimate"].as_f64()
}

fn bench_ids(criterion_dir: &Path, group: &str) -> Vec<String> {
    let mut ids: Vec<String> = fs::read_dir(criterion_dir.join(group))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("new").join("estimates.json").is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .map(|name| format!("{group}/{name}"))
        .collect();
    ids.sort();
    ids
}

pub(crate) fn baseline(args: &[String]) -> Result<(), String> {
    let dir = Path::new(args.get(2).ok_or("baseline needs <criterion-dir>")?);
    let mut benches = Map::new();
    for group in ["verify", "decode", "bind"] {
        for id in bench_ids(dir, group) {
            let ns = median_ns(dir, &id).ok_or_else(|| format!("no estimate for {id}"))?;
            benches.insert(id, json!(ns));
        }
    }
    if benches.is_empty() {
        return Err(format!("no criterion estimates under {}", dir.display()));
    }
    let doc = json!({
        "environment": env::environment(args),
        "load": env::load_sample(),
        "unit": "median ns per call (criterion)",
        "benches": benches,
    });
    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    writeln!(std::io::stdout().lock(), "{text}").map_err(|e| e.to_string())
}

pub(crate) fn gate(args: &[String]) -> Result<(), String> {
    let baseline_path = args
        .get(2)
        .ok_or("gate needs <baseline.json> <criterion-dir>")?;
    let dir = Path::new(
        args.get(3)
            .ok_or("gate needs <baseline.json> <criterion-dir>")?,
    );
    let max_pct = args.get(4).map_or(Ok(DEFAULT_MAX_REGRESS_PCT), |v| {
        v.parse::<f64>().map_err(|e| e.to_string())
    })?;
    let text = fs::read(baseline_path).map_err(|e| format!("{baseline_path}: {e}"))?;
    let base: Value = serde_json::from_slice(&text).map_err(|e| e.to_string())?;
    let (base_host, this_host) = (
        base["environment"]["host_id"].as_str().unwrap_or(""),
        env::host_id(),
    );
    if base_host != this_host {
        return Err(format!(
            "baseline is for host '{base_host}' but this host is '{this_host}'; set NSO_POW_HOST_ID or create a baseline with scripts/bench-gate.sh --update"
        ));
    }
    let mut out = std::io::stdout().lock();
    let mut failed = false;
    let benches = base["benches"]
        .as_object()
        .ok_or("baseline has no benches")?;
    for (id, was) in benches.iter().filter(|(id, _)| id.starts_with("verify/")) {
        let was = was.as_f64().ok_or("bad baseline value")?;
        let now = median_ns(dir, id).ok_or_else(|| format!("no current estimate for {id}"))?;
        let pct = (now / was - 1.0) * 100.0;
        let bad = pct >= max_pct;
        failed |= bad;
        writeln!(
            out,
            "{} {id}: baseline {was:.1} ns, now {now:.1} ns ({pct:+.1} %)",
            if bad { "FAIL" } else { "ok  " }
        )
        .map_err(|e| e.to_string())?;
    }
    if failed {
        return Err(format!(
            "verify regressed by {max_pct} % or more against the baseline of {this_host}"
        ));
    }
    writeln!(out, "bench gate: OK").map_err(|e| e.to_string())
}
