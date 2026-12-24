//! A `bench` report (DATA.md, format 2) from Rust's harnesses: `instructions`
//! from Gungraun's summaries, and `wall_ns` from Criterion's estimates, with
//! the runner they were measured on. A benchmark both harnesses name alike
//! has both metrics under one id. With `built_for`, the counts are that target's
//! (DATA.md, "Targets"). `commit` is $GITHUB_SHA, `run` the workflow
//! run's URL.

//
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

//
use super::{github_sha, or_none, run_url};
use crate::Result;
use crate::collect::GLOB;

//
use serde_json::{Map, Value, json};

#[derive(clap::Args)]
#[command(group = clap::ArgGroup::new("harness").args(["gungraun", "criterion"]).required(true).multiple(true))]
pub struct Args {
    /// Gungraun's output directory (`target/gungraun`, or `$GUNGRAUN_HOME`), benched with `--save-summary=json`.
    #[arg(long)]
    pub gungraun: Option<PathBuf>,

    /// Criterion's output directory (`target/criterion`, or `$CRITERION_HOME`).
    #[arg(long)]
    pub criterion: Option<PathBuf>,

    /// The machine class wall time was measured on, recorded with each `wall_ns`.
    #[arg(long, default_value = "github-hosted")]
    pub runner: String,

    /// The target the benchmarks were built for (`aarch64-linux`), which their counts go under.
    /// Wall time has its runner to tell machines apart, so there is none with it.
    #[arg(long, conflicts_with = "criterion", value_parser = target)]
    pub built_for: Option<String>,

    #[arg(long, default_value = "")]
    pub toolchain: String,

    #[arg(long)]
    pub output: PathBuf,
}

/// A target's name, as DATA.md has it.
fn target(name: &str) -> std::result::Result<String, String> {
    match name {
        "" => Err("a target's name isn't empty".into()),
        _ if name.contains(['/', '@']) => Err("a target's name has no `/` or `@`".into()),
        _ => Ok(name.into()),
    }
}

/// A benchmark's id, one metric's entry, and the file it's from.
type Found = Vec<(String, Value, PathBuf)>;

pub fn main(a: &Args) -> Result<()> {
    let mut found = Vec::new();
    if let Some(dir) = &a.gungraun {
        let mut counts = gungraun(dir)?;
        if let Some(target) = &a.built_for {
            for (_, entry, _) in &mut counts {
                *entry = json!({"targets": {target: entry.take()}});
            }
        }

        found.push(("instructions", counts));
    }
    if let Some(dir) = &a.criterion {
        found.push(("wall_ns", criterion(dir, &a.runner)?));
    }

    let benches = merge(found)?;
    let n = benches.len();
    let report = json!({"format": 2, "commit": github_sha(), "toolchain": or_none(&a.toolchain), "run": run_url(),
                        "benches": benches});
    super::write(&a.output, &report)?;
    println!("wrote {}: {n} benchmarks", a.output.display());

    Ok(())
}

/// Print the workspace's bench targets, `<package> <bench>` per line: what
/// the bench actions can run in a checkout.
pub fn targets() -> Result<()> {
    let meta = super::cargo_metadata(false)?;

    for p in meta["packages"].as_array().into_iter().flatten() {
        for t in p["targets"].as_array().into_iter().flatten() {
            if t["kind"].as_array().is_some_and(|k| k.iter().any(|k| k == "bench")) {
                println!("{} {}", p["name"].as_str().unwrap_or_default(), t["name"].as_str().unwrap_or_default());
            }
        }
    }

    Ok(())
}

/// Print the version of `gungraun` the workspace resolves to, or nothing when
/// it has none: the runner the bench actions need for a checkout.
pub fn runner() -> Result<()> {
    let meta = super::cargo_metadata(true)?;
    if let Some(version) = gungraun_version(&meta)? {
        println!("{version}");
    }

    Ok(())
}

/// The version of `gungraun` among a workspace's packages, if any; one runner
/// serves a checkout, so several are an error.
fn gungraun_version(meta: &Value) -> Result<Option<&str>> {
    let packages = meta["packages"].as_array().into_iter().flatten();
    let versions: BTreeSet<&str> =
        packages.filter(|p| p["name"] == "gungraun").filter_map(|p| p["version"].as_str()).collect();

    match versions.len() {
        0 | 1 => Ok(versions.first().copied()),
        _ => {
            let listed = versions.into_iter().collect::<Vec<_>>().join(" and ");
            Err(format!("error: the workspace resolves `gungraun` to {listed}: one runner serves a checkout"))
        }
    }
}

/// Each harness's benchmarks, by id; an id a harness has twice is an error.
fn merge(found: Vec<(&str, Found)>) -> Result<Map<String, Value>> {
    let mut benches: BTreeMap<String, Map<String, Value>> = BTreeMap::new();

    for (metric, rows) in found {
        let mut from: BTreeMap<String, PathBuf> = BTreeMap::new();
        for (id, entry, path) in rows {
            if let Some(first) = from.insert(id.clone(), path.clone()) {
                let (a, b) = (first.display(), path.display());
                return Err(format!("error: two benchmarks have the id `{id}`: {a} and {b}"));
            }

            benches.entry(id).or_default().insert(metric.to_string(), entry);
        }
    }

    Ok(benches.into_iter().map(|(id, metrics)| (id, Value::Object(metrics))).collect())
}

/// The files under `dir` that `pattern` matches, in order.
fn files(dir: &Path, pattern: &str) -> Result<Vec<PathBuf>> {
    let full = format!("{}/{pattern}", glob::Pattern::escape(&dir.to_string_lossy()));
    let paths = glob::glob_with(&full, GLOB).map_err(|e| format!("error: {}: {e}", dir.display()))?;

    paths.map(|p| p.map_err(|e| format!("error: {e}"))).collect()
}

fn read(path: &Path) -> Result<Value> {
    let bad = |e: &dyn std::fmt::Display| format!("error: {}: {e}", path.display());
    let raw = std::fs::read(path).map_err(|e| bad(&e))?;

    serde_json::from_slice(&raw).map_err(|e| bad(&e))
}

/// Each summary under `dir` (format 7, Gungraun 0.20): `<group>/<function>`
/// and its case id, if any, with Callgrind's instruction count.
fn gungraun(dir: &Path) -> Result<Found> {
    let mut found = Vec::new();

    for path in files(dir, "**/summary.json")? {
        let s = read(&path)?;
        let bad = |e: String| format!("error: {}: {e}", path.display());
        if s["version"] != "7" {
            let v = &s["version"];
            return Err(bad(format!("Gungraun's summary format {v}, but this reads format 7 (Gungraun 0.20)")));
        }

        let name = |k: &str| s[k].as_str().ok_or_else(|| bad(format!("no `{k}`")));
        let (group, function) = (name("group")?, name("function_name")?);
        let id: Vec<&str> = [group, function].into_iter().chain(s["id"].as_str().map(case)).collect();
        let callgrind = s["profiles"].as_array().into_iter().flatten().find(|p| p["tool"] == "Callgrind");
        let ir = callgrind.map(|p| &p["data"]["total"]["metrics"]["Ir"]["values"]["new"]).filter(|v| v.is_u64());
        let Some(ir) = ir else {
            return Err(bad("no Callgrind instruction count (`Ir`): Callgrind must be one of its tools".into()));
        };

        found.push((id.join("/"), json!({"value": ir}), path));
    }

    if found.is_empty() {
        let d = dir.display();
        return Err(format!("error: no Gungraun summaries under {d}: bench with `-- --save-summary=json`"));
    }

    Ok(found)
}

/// A Gungraun case id as the id's last part: one letter and then digits is
/// the number (`n10` is `10`), which the site lines a family up on.
fn case(id: &str) -> &str {
    let digits = id.get(1..).filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));

    match digits {
        Some(d) if id.as_bytes()[0].is_ascii_alphabetic() => d,
        _ => id,
    }
}

/// Each benchmark under `dir`, from its latest run (`new/`): its id, which
/// its directory's name is a sanitised form of, and its mean in nanoseconds
/// with the confidence interval's width over it as the spread.
fn criterion(dir: &Path, runner: &str) -> Result<Found> {
    let round = |x: f64, places: i32| (x * 10f64.powi(places)).round() / 10f64.powi(places);
    let mut found = Vec::new();

    for path in files(dir, "**/new/benchmark.json")? {
        let Some(id) = read(&path)?["full_id"].as_str().map(String::from) else {
            return Err(format!("error: {}: no `full_id`", path.display()));
        };

        let estimates = path.with_file_name("estimates.json");
        let mean = &read(&estimates)?["mean"];
        let interval = &mean["confidence_interval"];
        let (Some(value), Some(low), Some(high)) =
            (mean["point_estimate"].as_f64(), interval["lower_bound"].as_f64(), interval["upper_bound"].as_f64())
        else {
            return Err(format!("error: {}: no `mean` with its confidence interval", estimates.display()));
        };

        let spread = (value != 0.0).then(|| round((high - low) / value, 4));
        found.push((id, json!({"value": round(value, 1), "spread": spread, "runner": runner}), path));
    }

    if found.is_empty() {
        return Err(format!("error: no Criterion benchmarks under {}", dir.display()));
    }

    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real output: Gungraun 0.20.2's (valgrind 3.22, Ubuntu 24.04), run
    /// twice with the code changed in between, so each summary has the old
    /// count beside the new; and Criterion 0.8.2's, run twice, so each
    /// benchmark has `base/` beside `new/`.
    fn fixture(harness: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rust-bench").join(harness)
    }

    #[test]
    fn gungraun_and_criterion() {
        let found = vec![
            ("instructions", gungraun(&fixture("gungraun")).unwrap()),
            ("wall_ns", criterion(&fixture("criterion"), "github-hosted").unwrap()),
        ];
        let wall = |value: f64, spread: f64| json!({"value": value, "spread": spread, "runner": "github-hosted"});

        assert_eq!(
            Value::Object(merge(found).unwrap()),
            json!({
                "framing/decode/jsonrpc@1/16": {"wall_ns": wall(17.0, 0.0718)},
                "parse/large/10": {"instructions": {"value": 134}, "wall_ns": wall(12.0, 0.1276)},
                "parse/large/100": {"instructions": {"value": 1124}, "wall_ns": wall(101.1, 0.0635)},
                "parse/many/sizes_0": {"instructions": {"value": 28}},
                "parse/simple": {"instructions": {"value": 134}, "wall_ns": wall(12.9, 0.2949)},
            })
        );
    }

    #[test]
    fn counts_built_for_a_target() {
        let d = tempfile::tempdir().unwrap();
        let args = |built_for: Option<&str>| Args {
            gungraun: Some(fixture("gungraun")),
            criterion: None,
            runner: "github-hosted".into(),
            built_for: built_for.map(String::from),
            toolchain: String::new(),
            output: d.path().join("r.json"),
        };
        let count = |built_for| {
            main(&args(built_for)).unwrap();
            read(&d.path().join("r.json")).unwrap()["benches"]["parse/simple"]["instructions"].clone()
        };

        assert_eq!(count(None), json!({"value": 134}));
        assert_eq!(count(Some("aarch64-linux")), json!({"targets": {"aarch64-linux": {"value": 134}}}));
        assert_eq!(target("wasm32"), Ok("wasm32".into()));
        assert!(["", "a/b", "a@b"].iter().all(|t| target(t).is_err()));
    }

    #[test]
    fn an_id_twice_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        let simple = fixture("gungraun").join("fixture/instructions/parse/simple/summary.json");
        for target in ["one", "two"] {
            std::fs::create_dir(d.path().join(target)).unwrap();
            std::fs::copy(&simple, d.path().join(target).join("summary.json")).unwrap();
        }

        let e = merge(vec![("instructions", gungraun(d.path()).unwrap())]).unwrap_err();
        let at = |t: &str| d.path().join(t).join("summary.json").display().to_string();
        assert_eq!(e, format!("error: two benchmarks have the id `parse/simple`: {} and {}", at("one"), at("two")));
    }

    #[test]
    fn other_formats_and_none() {
        let d = tempfile::tempdir().unwrap();
        assert!(gungraun(d.path()).unwrap_err().contains("no Gungraun summaries under"));
        assert!(criterion(d.path(), "x").unwrap_err().contains("no Criterion benchmarks under"));

        std::fs::write(d.path().join("summary.json"), r#"{"version": "6"}"#).unwrap();
        let e = gungraun(d.path()).unwrap_err();
        assert!(e.ends_with("Gungraun's summary format \"6\", but this reads format 7 (Gungraun 0.20)"), "{e}");
    }

    #[test]
    fn the_gungraun_a_workspace_resolves_to() {
        let meta = |versions: &[&str]| {
            let gungraun = versions.iter().map(|v| json!({"name": "gungraun", "version": v}));
            json!({"packages": gungraun.chain([json!({"name": "criterion", "version": "0.8.2"})]).collect::<Vec<_>>()})
        };

        assert_eq!(gungraun_version(&meta(&[])), Ok(None));
        assert_eq!(gungraun_version(&meta(&["0.20.2"])), Ok(Some("0.20.2")));
        let e = "error: the workspace resolves `gungraun` to 0.20.1 and 0.20.2: one runner serves a checkout";
        assert_eq!(gungraun_version(&meta(&["0.20.2", "0.20.1"])), Err(e.to_string()));
    }

    #[test]
    fn case_ids() {
        let ids =
            [("n10", "10"), ("b4096", "4096"), ("sizes_0", "sizes_0"), ("n", "n"), ("10", "10"), ("nn10", "nn10")];
        for (id, part) in ids {
            assert_eq!(case(id), part, "{id}");
        }
    }
}
