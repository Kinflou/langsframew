//! Producers: each writes one kind's report (DATA.md) for `publish` to
//! commit. A failure is a message for stderr and exit status 1.

pub mod bench;
pub mod compile;
pub mod coverage;
pub mod fuzz;
pub mod merge;
pub mod size;

//
use std::path::Path;

//
use crate::Result;

//
use serde_json::Value;

/// The workflow run's URL, from GitHub Actions' environment.
pub fn run_url() -> Option<String> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let (id, repo) = (var("GITHUB_RUN_ID")?, var("GITHUB_REPOSITORY")?);
    let server = std::env::var("GITHUB_SERVER_URL").unwrap_or_else(|_| "https://github.com".into());

    Some(format!("{server}/{repo}/actions/runs/{id}"))
}

/// `$GITHUB_SHA`, the commit a report measured.
pub fn github_sha() -> Option<String> {
    std::env::var("GITHUB_SHA").ok()
}

/// Write `v` with two-space indents and a final newline.
pub fn write(path: &Path, v: &Value) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }

    let text = serde_json::to_string_pretty(v).expect("JSON") + "\n";

    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// `cargo metadata`: the workspace's packages, and with `deps` every package
/// it resolves to.
pub fn cargo_metadata(deps: bool) -> Result<Value> {
    let p = std::process::Command::new("cargo")
        .args(["metadata", "--format-version", "1"])
        .args((!deps).then_some("--no-deps"))
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !p.status.success() {
        return Err(format!("cargo metadata failed:\n{}", String::from_utf8_lossy(&p.stderr)));
    }

    serde_json::from_slice(&p.stdout).map_err(|e| format!("cargo metadata: {e}"))
}

/// None for an empty string.
pub fn or_none(s: &str) -> Option<&str> {
    (!s.is_empty()).then_some(s)
}
