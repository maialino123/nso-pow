//! Baseline writing and the 10 % regression gate over criterion output.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::env;
use crate::error::BenchError;
use crate::print_line;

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

fn read_json(path: &str) -> Result<Value, BenchError> {
    let bytes = fs::read(path).map_err(|e| BenchError::Read {
        path: PathBuf::from(path),
        kind: e.kind(),
    })?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// `pow-bench baseline <criterion-dir> <load-before.json>`
pub(crate) fn baseline(args: &[String]) -> Result<(), BenchError> {
    let (Some(dir), Some(load_before)) = (args.get(2), args.get(3)) else {
        return Err(BenchError::Usage);
    };
    let dir = Path::new(dir);
    let mut benches = Map::new();
    for id in bench_ids(dir, "verify") {
        let ns = median_ns(dir, &id).ok_or_else(|| BenchError::NoEstimate(id.clone()))?;
        benches.insert(id, json!(ns));
    }
    if benches.is_empty() {
        return Err(BenchError::NoEstimate(format!(
            "any verify bench under {}",
            dir.display()
        )));
    }
    let doc = json!({
        "environment": env::environment("sh scripts/bench-gate.sh --update")?,
        "load_before": read_json(load_before)?,
        "load_after": env::load_sample()?,
        "unit": "median ns per call (criterion)",
        "benches": benches,
    });
    print_line(&serde_json::to_string_pretty(&doc)?)
}

/// `pow-bench gate <baseline.json> <criterion-dir> <load-before.json> [max-regress-pct]`
pub(crate) fn gate(args: &[String]) -> Result<(), BenchError> {
    let (Some(baseline_path), Some(dir), Some(load_before)) =
        (args.get(2), args.get(3), args.get(4))
    else {
        return Err(BenchError::Usage);
    };
    let dir = Path::new(dir);
    let max_pct = match args.get(5) {
        None => DEFAULT_MAX_REGRESS_PCT,
        Some(v) => v
            .parse::<f64>()
            .map_err(|_| BenchError::NotANumber(v.clone()))?,
    };
    let base = read_json(baseline_path)?;
    let baseline_host = base["environment"]["host_id"]
        .as_str()
        .unwrap_or("")
        .to_string();
    let this_host = env::host_id();
    if baseline_host != this_host {
        return Err(BenchError::HostMismatch {
            baseline: baseline_host,
            this: this_host,
        });
    }
    print_line(&format!("host: {this_host}"))?;
    print_line(&format!("load before: {}", read_json(load_before)?))?;
    let mut failed = false;
    let benches = base["benches"]
        .as_object()
        .ok_or_else(|| BenchError::NoEstimate("benches in the baseline".to_string()))?;
    for (id, was) in benches.iter().filter(|(id, _)| id.starts_with("verify/")) {
        let was = was
            .as_f64()
            .ok_or_else(|| BenchError::NoEstimate(id.clone()))?;
        let now = median_ns(dir, id).ok_or_else(|| BenchError::NoEstimate(id.clone()))?;
        let pct = (now / was - 1.0) * 100.0;
        let bad = pct >= max_pct;
        failed |= bad;
        print_line(&format!(
            "{} {id}: baseline {was:.1} ns, now {now:.1} ns ({pct:+.1} %)",
            if bad { "FAIL" } else { "ok  " }
        ))?;
    }
    print_line(&format!("load after: {}", env::load_sample()?))?;
    if failed {
        return Err(BenchError::Regressed {
            max_pct,
            host: this_host,
        });
    }
    print_line("bench gate: OK")
}
