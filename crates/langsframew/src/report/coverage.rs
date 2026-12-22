//! Convert `cargo llvm-cov --json --summary-only` output into a `coverage`
//! report (DATA.md): units are the workspace's crates, found with `cargo
//! metadata`.

//
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

//
use super::{github_sha, or_none, run_url};
use crate::Result;

//
use serde_json::{Map, Value, json};

/// `{key: (covered, total)}`; branches only `with_branches`.
type Counts = BTreeMap<&'static str, (u64, u64)>;

fn counts(summary: &Value, with_branches: bool) -> Counts {
    ["lines", "functions", "branches"]
        .into_iter()
        .filter(|k| *k != "branches" || with_branches)
        .filter_map(|k| Some((k, (summary[k]["covered"].as_u64()?, summary[k]["count"].as_u64()?))))
        .collect()
}

fn as_json(c: &Counts) -> Value {
    c.iter()
        .map(|(k, (covered, total))| (k.to_string(), json!({"covered": covered, "total": total})))
        .collect::<Map<_, _>>()
        .into()
}

/// The package whose directory contains `filename` (the deepest wins).
fn crate_of<'a>(filename: &str, packages: &'a [(String, String)]) -> Option<&'a str> {
    packages
        .iter()
        .filter(|(_, dir)| filename.starts_with(&format!("{}/", dir.trim_end_matches('/'))))
        .max_by_key(|(_, dir)| dir.len())
        .map(|(name, _)| name.as_str())
}

pub fn convert(
    llvm: &Value,
    packages: &[(String, String)],
    commit: Option<String>,
    toolchain: &str,
    run: Option<String>,
    tool: &str,
) -> Result<Value> {
    let data = &llvm["data"][0];
    if !data["totals"].is_object() {
        return Err("error: no `data[0].totals` in the llvm-cov export".into());
    }

    let with_branches = data["totals"]["branches"]["count"].as_u64().is_some_and(|n| n > 0);
    let mut units: BTreeMap<&str, Counts> = BTreeMap::new();

    for f in data["files"].as_array().into_iter().flatten() {
        let Some(krate) = crate_of(f["filename"].as_str().unwrap_or(""), packages) else { continue };
        let u = units.entry(krate).or_default();
        for (k, (c, t)) in counts(&f["summary"], with_branches) {
            let e = u.entry(k).or_default();
            *e = (e.0 + c, e.1 + t);
        }
    }

    let units: Map<String, Value> = units.iter().map(|(k, c)| (k.to_string(), as_json(c))).collect();
    let tool = or_none(tool).unwrap_or("cargo-llvm-cov");

    Ok(json!({"format": 1, "commit": commit, "toolchain": or_none(toolchain), "run": run, "tool": tool,
              "totals": as_json(&counts(&data["totals"], with_branches)), "units": units}))
}

fn workspace_packages() -> Result<Vec<(String, String)>> {
    let meta = super::cargo_metadata(false)?;
    let package = |p: &Value| {
        let dir = Path::new(p["manifest_path"].as_str()?).parent()?.to_string_lossy().into_owned();

        Some((p["name"].as_str()?.to_string(), dir))
    };

    Ok(meta["packages"].as_array().into_iter().flatten().filter_map(package).collect())
}

#[derive(clap::Args)]
pub struct Args {
    #[arg(long)]
    pub input: PathBuf,
    #[arg(long)]
    pub output: PathBuf,
    #[arg(long, default_value = "")]
    pub tool: String,
    #[arg(long, default_value = "")]
    pub toolchain: String,
}

pub fn main(a: &Args) -> Result<()> {
    let bad = |e: &dyn std::fmt::Display| format!("error: {}: {e}", a.input.display());
    let text = std::fs::read_to_string(&a.input).map_err(|e| bad(&e))?;
    let llvm: Value = serde_json::from_str(&text).map_err(|e| bad(&e))?;
    let report = convert(&llvm, &workspace_packages()?, github_sha(), &a.toolchain, run_url(), &a.tool)?;
    super::write(&a.output, &report)?;
    let lines = &report["totals"]["lines"];
    let n = report["units"].as_object().map_or(0, Map::len);
    println!("wrote {}: {n} crates, lines {}/{}", a.output.display(), lines["covered"], lines["total"]);

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summ(lc: u64, lt: u64, fc: u64, ft: u64, bc: u64, bt: u64) -> Value {
        json!({"lines": {"count": lt, "covered": lc, "percent": 0},
               "functions": {"count": ft, "covered": fc, "percent": 0},
               "regions": {"count": 9, "covered": 9, "percent": 100},
               "branches": {"count": bt, "covered": bc, "percent": 0}})
    }

    fn pkgs() -> Vec<(String, String)> {
        vec![("a".into(), "/w/crates/a".into()), ("a-extra".into(), "/w/crates/a-extra".into())]
    }

    #[test]
    fn converts() {
        let llvm = json!({"type": "llvm.coverage.json.export", "version": "2.0.1", "data": [{
            "files": [
                {"filename": "/w/crates/a/src/lib.rs", "summary": summ(8, 10, 1, 2, 0, 0)},
                {"filename": "/w/crates/a/src/x.rs", "summary": summ(1, 5, 0, 1, 0, 0)},
                {"filename": "/w/crates/a-extra/src/lib.rs", "summary": summ(3, 3, 1, 1, 0, 0)},
                {"filename": "/w/crates/a/tests/t.rs", "summary": summ(2, 2, 1, 1, 0, 0)},
                {"filename": "/w/other/z.rs", "summary": summ(9, 9, 9, 9, 0, 0)}],
            "totals": summ(23, 29, 12, 14, 0, 0)}]});
        let r = convert(&llvm, &pkgs(), Some("sha".into()), "rustc 1", Some("http://run".into()), "cargo-llvm-cov 0.6")
            .unwrap();
        assert_eq!(
            r["totals"],
            json!({"lines": {"covered": 23, "total": 29}, "functions": {"covered": 12, "total": 14}})
        );
        assert_eq!(
            r["units"]["a"],
            json!({"lines": {"covered": 11, "total": 17}, "functions": {"covered": 2, "total": 4}})
        );
        assert_eq!(r["units"]["a-extra"]["lines"], json!({"covered": 3, "total": 3}));
        assert_eq!(r["units"].as_object().unwrap().len(), 2);
        assert_eq!((&r["format"], &r["commit"], &r["tool"]), (&json!(1), &json!("sha"), &json!("cargo-llvm-cov 0.6")));
    }

    #[test]
    fn branches_when_present() {
        let l = json!({"data": [{"files": [{"filename": "/w/crates/a/src/lib.rs", "summary": summ(1, 1, 1, 1, 2, 4)}],
                                 "totals": summ(1, 1, 1, 1, 2, 4)}]});
        let r = convert(&l, &pkgs(), None, "", None, "").unwrap();
        assert_eq!(r["totals"]["branches"], json!({"covered": 2, "total": 4}));
        assert_eq!(r["units"]["a"]["branches"], json!({"covered": 2, "total": 4}));
    }
}
