//! Turn cargo's `--timings` report into a `compile` report (DATA.md). The
//! HTML report embeds `const UNIT_DATA = [...]` (one entry per compiled unit,
//! with `name`, `start`, `duration` in seconds); durations are summed per
//! workspace crate (build scripts included) and the total is the end of the
//! last unit.

use super::{Result, github_sha, or_none, run_url};
use crate::py::{Num, obj};
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static UNIT_DATA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?sm)^const UNIT_DATA = (\[.*?^\]);?$").unwrap());

pub fn unit_data(html: &str) -> Result<Vec<Value>> {
    let m = UNIT_DATA.captures(html).ok_or("error: no UNIT_DATA in the timing report; has cargo's format changed?")?;
    serde_json::from_str(&m[1]).map_err(|e| format!("error: UNIT_DATA doesn't parse: {e}"))
}

pub struct Meta<'a> {
    pub commit: Value,
    pub toolchain: &'a str,
    pub run: Option<String>,
    pub runner: &'a str,
    pub profile: String,
}

pub fn convert(units: &[Value], members: &HashSet<String>, meta: Meta) -> Result<Value> {
    let num = |u: &Value, k: &str| Num::of(&u[k]).ok_or(format!("error: a unit without a numeric `{k}`"));
    let mut secs: BTreeMap<String, Num> = BTreeMap::new();
    for u in units {
        if let Some(name) = u["name"].as_str().filter(|n| members.contains(*n)) {
            let d = num(u, "duration")?;
            let s = secs.entry(name.to_string()).or_insert(Num::Int(0));
            *s = *s + d;
        }
    }
    if units.is_empty() {
        return Err("error: the timing report has no units (nothing was rebuilt?)".into());
    }
    let mut total: Option<Num> = None;
    for u in units {
        let end = num(u, "start")? + num(u, "duration")?;
        if total.is_none_or(|t| end.f() > t.f()) {
            total = Some(end);
        }
    }
    let units: Map<String, Value> =
        secs.into_iter().map(|(k, v)| (k, obj([("seconds", v.round(2).value())]))).collect();
    Ok(obj([
        ("format", 1.into()),
        ("commit", meta.commit),
        ("toolchain", or_none(meta.toolchain)),
        ("run", meta.run.map_or(Value::Null, Value::from)),
        ("runner", meta.runner.into()),
        ("profile", meta.profile.into()),
        ("total_seconds", total.expect("a unit").round(2).value()),
        ("units", Value::Object(units)),
    ]))
}

/// The cargo profile that `cargo build` arguments select.
pub fn profile_of(args: &str) -> String {
    let toks: Vec<&str> = args.split_whitespace().collect();
    for (i, t) in toks.iter().enumerate() {
        if *t == "--release" {
            return "release".into();
        }
        if *t == "--profile" && i + 1 < toks.len() {
            return toks[i + 1].into();
        }
        if let Some(p) = t.strip_prefix("--profile=") {
            return p.into();
        }
    }
    "dev".into()
}

pub fn main(output: &Path, runner: &str, cargo_args: &str, toolchain: &str, timings: Option<&Path>) -> Result<()> {
    let meta = super::cargo_metadata()?;
    let members: HashSet<String> = meta["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["name"].as_str().map(str::to_string))
        .collect();
    let html_path = match timings {
        Some(t) => t.to_path_buf(),
        None => {
            PathBuf::from(meta["target_directory"].as_str().unwrap_or("target")).join("cargo-timings/cargo-timing.html")
        }
    };
    let html = std::fs::read_to_string(&html_path).map_err(|e| format!("error: {}: {e}", html_path.display()))?;
    let report = convert(
        &unit_data(&html)?,
        &members,
        Meta { commit: github_sha(), toolchain, run: run_url(), runner, profile: profile_of(cargo_args) },
    )?;
    super::write(output, &report, true)?;
    let n = report["units"].as_object().map_or(0, Map::len);
    let total = crate::py::py_str(&report["total_seconds"]);
    println!("wrote {}: {n} crates, {total}s total", output.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HTML: &str = r#"<script>
const UNIT_DATA = [
  {"i": 0, "name": "serde", "version": "1", "mode": "todo", "start": 0.1, "duration": 4.0, "sections": [["a", {"start": 0}]]},
  {"i": 1, "name": "a", "version": "0.1.0", "mode": "run-custom-build", "start": 0.2, "duration": 0.5},
  {"i": 2, "name": "a", "version": "0.1.0", "mode": "todo", "start": 4.1, "duration": 2.004},
  {"i": 3, "name": "b", "version": "0.1.0", "mode": "todo", "start": 6.2, "duration": 1.5}
];
const CONCURRENCY_DATA = [
  {"t": 0}
];
</script>"#;

    #[test]
    fn converts() {
        let members: HashSet<String> = ["a", "b"].map(String::from).into();
        let meta = Meta {
            commit: "sha".into(),
            toolchain: "rustc 1",
            run: None,
            runner: "github-hosted",
            profile: "release".into(),
        };
        let r = convert(&unit_data(HTML).unwrap(), &members, meta).unwrap();
        assert_eq!(r["units"], json!({"a": {"seconds": 2.5}, "b": {"seconds": 1.5}}));
        assert_eq!(r["total_seconds"], json!(7.7));
        assert_eq!(
            (&r["format"], &r["runner"], &r["profile"]),
            (&json!(1), &json!("github-hosted"), &json!("release"))
        );
    }

    #[test]
    fn profiles() {
        assert_eq!(profile_of("--workspace --release"), "release");
        assert_eq!(profile_of("--profile=ci -p x"), "ci");
        assert_eq!(profile_of("--workspace"), "dev");
    }

    #[test]
    fn missing() {
        assert!(unit_data("<html></html>").is_err());
    }
}
