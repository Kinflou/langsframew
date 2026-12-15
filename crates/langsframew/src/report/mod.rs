//! Producers: each writes one kind's report (DATA.md) for `publish` to
//! commit. A failure is a message for stderr and exit status 1.

pub mod compile;
pub mod coverage;
pub mod fuzz;
pub mod size;

use serde_json::Value;
use std::path::Path;

pub type Result<T> = std::result::Result<T, String>;

/// The workflow run's URL, from GitHub Actions' environment.
pub fn run_url() -> Option<String> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let (id, repo) = (var("GITHUB_RUN_ID")?, var("GITHUB_REPOSITORY")?);
    let server = std::env::var("GITHUB_SERVER_URL").unwrap_or_else(|_| "https://github.com".into());
    Some(format!("{server}/{repo}/actions/runs/{id}"))
}

/// `$GITHUB_SHA`, the commit a report measured.
pub fn github_sha() -> Value {
    std::env::var("GITHUB_SHA").map_or(Value::Null, Value::from)
}

/// Write `v` with two-space indents (keys sorted or as built), and a final newline.
pub fn write(path: &Path, v: &Value, sort_keys: bool) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(path, crate::py::dumps_pretty(v, sort_keys) + "\n").map_err(|e| format!("{}: {e}", path.display()))
}

/// `cargo metadata --no-deps`.
pub fn cargo_metadata() -> Result<Value> {
    let p = std::process::Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !p.status.success() {
        return Err(format!("cargo metadata failed:\n{}", String::from_utf8_lossy(&p.stderr)));
    }
    serde_json::from_slice(&p.stdout).map_err(|e| format!("cargo metadata: {e}"))
}

/// A string as an optional JSON value: `x or None`.
pub fn or_none(s: &str) -> Value {
    if s.is_empty() { Value::Null } else { s.into() }
}
