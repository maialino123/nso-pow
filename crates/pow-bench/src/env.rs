//! Host evidence: which machine, how loaded.

use std::process::Command;

use serde_json::{Value, json};

use crate::error::BenchError;

fn capture(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

pub(crate) fn cpu_brand() -> String {
    capture("sysctl", &["-n", "machdep.cpu.brand_string"])
        .or_else(|| {
            std::fs::read_to_string("/proc/cpuinfo").ok().and_then(|t| {
                t.lines()
                    .find_map(|l| l.strip_prefix("model name"))
                    .map(|l| l.trim_start_matches([' ', '\t', ':']).to_string())
            })
        })
        .unwrap_or_else(|| "unknown".to_string())
}

/// The owner-neutral host label: `NSO_POW_HOST_ID`, else the CPU brand slug plus
/// 8 hex characters of a hash of the hostname (the hostname is never written).
pub(crate) fn host_id() -> String {
    if let Ok(id) = std::env::var("NSO_POW_HOST_ID") {
        return slug(&id);
    }
    let hostname = capture("hostname", &[]).unwrap_or_default();
    let hash = hostname_hash8(&hostname);
    format!("{}-{hash}", slug(&cpu_brand()))
}

fn hostname_hash8(text: &str) -> String {
    // FNV-1a: a stable, dependency-free label, not a security boundary.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:08x}", h >> 32)
}

/// Numeric host-load sample: `ak host status` figures plus the 1-minute load
/// average. Raw output is never stored. A field that cannot be read is an error:
/// a load sample with holes is not evidence.
pub(crate) fn load_sample() -> Result<Value, BenchError> {
    let status = capture("ak", &["host", "status"]).unwrap_or_default();
    let mut cpu_busy = None;
    let mut cores = None;
    let mut mem_used = None;
    for line in status.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["cpu", pct, "busy,", n, "cores", ..] => {
                cpu_busy = pct.trim_end_matches('%').parse::<f64>().ok();
                cores = n.parse::<u64>().ok();
            }
            ["memory", pct, ..] => mem_used = pct.trim_end_matches('%').parse::<f64>().ok(),
            _ => {}
        }
    }
    let load_1m = capture("uptime", &[]).and_then(|u| {
        let tail = u
            .rsplit("load average")
            .next()?
            .trim_start_matches(['s', ':', ' ']);
        tail.split([' ', ','])
            .find(|t| !t.is_empty())?
            .parse::<f64>()
            .ok()
    });
    Ok(json!({
        "cpu_busy_pct": cpu_busy.ok_or(BenchError::LoadSample("cpu_busy_pct"))?,
        "cores": cores.ok_or(BenchError::LoadSample("cores"))?,
        "memory_used_pct": mem_used.ok_or(BenchError::LoadSample("memory_used_pct"))?,
        "load_avg_1m": load_1m.ok_or(BenchError::LoadSample("load_avg_1m"))?,
    }))
}

/// Host evidence for a result file. `command` is what the reader can re-run; it
/// never carries a local path.
pub(crate) fn environment(command: &str) -> Result<Value, BenchError> {
    Ok(json!({
        "host_id": host_id(),
        "cpu": cpu_brand(),
        "os": capture("uname", &["-sr"]).ok_or(BenchError::Setup("cannot read the OS (uname -sr)".to_string()))?,
        "arch": std::env::consts::ARCH,
        "toolchain": capture("rustc", &["-V"]).ok_or(BenchError::Setup("cannot read the toolchain (rustc -V)".to_string()))?,
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "command": command,
    }))
}
