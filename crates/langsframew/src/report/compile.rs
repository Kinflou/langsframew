//! Turn cargo's `--timings` report into a `compile` report (DATA.md). The
//! HTML report embeds `const UNIT_DATA = [...]` (one entry per compiled unit,
//! with `name`, `start`, `duration` in seconds); durations are summed per
//! workspace crate (build scripts included) and the total is the end of the
//! last unit.

//
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

//
use super::{github_sha, or_none, run_url};
use crate::Result;

//
use regex::Regex;
use serde_json::{Map, Value, json};

static UNIT_DATA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?sm)^const UNIT_DATA = (\[.*?^\]);?$").unwrap());

pub fn unit_data(html: &str) -> Result<Vec<Value>> {
    let m = UNIT_DATA.captures(html).ok_or("error: no UNIT_DATA in the timing report; has cargo's format changed?")?;

    serde_json::from_str(&m[1]).map_err(|e| format!("error: UNIT_DATA doesn't parse: {e}"))
}

pub struct Meta<'a> {
    pub commit: Option<String>,
    pub toolchain: &'a str,
    pub run: Option<String>,
    pub runner: &'a str,
    pub profile: String,
}

pub fn convert(units: &[Value], members: &HashSet<String>, meta: Meta) -> Result<Value> {
    let num = |u: &Value, k: &str| u[k].as_f64().ok_or(format!("error: a unit without a numeric `{k}`"));
    let round = |x: f64| (x * 100.0).round() / 100.0;
    let mut secs: BTreeMap<&str, f64> = BTreeMap::new();
    let mut total = None::<f64>;

    for u in units {
        if let Some(name) = u["name"].as_str().filter(|n| members.contains(*n)) {
            *secs.entry(name).or_default() += num(u, "duration")?;
        }

        total = Some(total.unwrap_or(0.0).max(num(u, "start")? + num(u, "duration")?));
    }

    let total = total.ok_or("error: the timing report has no units (nothing was rebuilt?)")?;
    let units: Map<String, Value> =
        secs.into_iter().map(|(k, v)| (k.to_string(), json!({"seconds": round(v)}))).collect();

    Ok(json!({"format": 1, "commit": meta.commit, "toolchain": or_none(meta.toolchain), "run": meta.run,
              "runner": meta.runner, "profile": meta.profile, "total_seconds": round(total), "units": units}))
}

/// The cargo profile that `cargo build` arguments select.
pub fn profile_of(args: &str) -> String {
    let toks: Vec<&str> = args.split_whitespace().collect();

    for (i, t) in toks.iter().enumerate() {
        match *t {
            "--release" => return "release".into(),
            "--profile" if i + 1 < toks.len() => return toks[i + 1].into(),
            _ => {
                if let Some(p) = t.strip_prefix("--profile=") {
                    return p.into();
                }
            }
        }
    }

    "dev".into()
}

#[derive(clap::Args)]
pub struct Args {
    #[arg(long)]
    pub output: PathBuf,
    #[arg(long, default_value = "github-hosted")]
    pub runner: String,

    /// The cargo build arguments, which name the profile.
    #[arg(long, default_value = "--release", allow_hyphen_values = true)]
    pub profile: String,
    #[arg(long, default_value = "")]
    pub toolchain: String,

    /// The timing report to read (default: the target directory's latest).
    #[arg(long)]
    pub timings: Option<PathBuf>,
}

pub fn main(a: &Args) -> Result<()> {
    let meta = super::cargo_metadata(false)?;
    let members: HashSet<String> =
        meta["packages"].as_array().into_iter().flatten().filter_map(|p| Some(p["name"].as_str()?.into())).collect();
    let html_path = a.timings.as_deref().map_or_else(
        || PathBuf::from(meta["target_directory"].as_str().unwrap_or("target")).join("cargo-timings/cargo-timing.html"),
        Path::to_path_buf,
    );
    let html = std::fs::read_to_string(&html_path).map_err(|e| format!("error: {}: {e}", html_path.display()))?;
    let meta = Meta {
        commit: github_sha(),
        toolchain: &a.toolchain,
        run: run_url(),
        runner: &a.runner,
        profile: profile_of(&a.profile),
    };

    let report = convert(&unit_data(&html)?, &members, meta)?;
    super::write(&a.output, &report)?;
    let n = report["units"].as_object().map_or(0, Map::len);
    println!("wrote {}: {n} crates, {}s total", a.output.display(), report["total_seconds"]);

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
            commit: Some("sha".into()),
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
