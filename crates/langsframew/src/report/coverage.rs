//! Convert `cargo llvm-cov --json --summary-only` output into a `coverage`
//! report (DATA.md): units are the workspace's crates, found with `cargo
//! metadata`.

use super::{Result, github_sha, or_none, run_url};
use crate::py::{Num, obj, py_str, truthy};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

const KEYS: [&str; 3] = ["lines", "functions", "branches"];

fn counts(summary: &Value, with_branches: bool) -> Map<String, Value> {
    let mut out = Map::new();
    for k in KEYS {
        if let Some(v) = summary.get(k).and_then(Value::as_object)
            && v.contains_key("covered")
            && v.contains_key("count")
            && (k != "branches" || with_branches)
        {
            out.insert(k.into(), obj([("covered", v["covered"].clone()), ("total", v["count"].clone())]));
        }
    }
    out
}

/// The package whose directory contains `filename` (the deepest wins).
fn crate_of<'a>(filename: &str, packages: &'a [(String, String)]) -> Option<&'a str> {
    let mut best: Option<&(String, String)> = None;
    for p in packages {
        if filename.starts_with(&format!("{}/", p.1.trim_end_matches('/')))
            && best.is_none_or(|b| p.1.len() > b.1.len())
        {
            best = Some(p);
        }
    }
    best.map(|b| b.0.as_str())
}

pub fn convert(
    llvm: &Value,
    packages: &[(String, String)],
    commit: Value,
    toolchain: &str,
    run: Option<String>,
    tool: &str,
) -> Result<Value> {
    let data = llvm.get("data").and_then(|d| d.get(0)).ok_or("error: no `data` in the llvm-cov export")?;
    let totals = data.get("totals").ok_or("error: no `totals` in the llvm-cov export")?;
    let with_branches = totals.get("branches").and_then(|b| b.get("count")).is_some_and(truthy);
    let mut units: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    for f in data.get("files").and_then(Value::as_array).into_iter().flatten() {
        let Some(krate) = crate_of(f["filename"].as_str().unwrap_or(""), packages) else { continue };
        let u = units.entry(krate.to_string()).or_insert_with(|| {
            KEYS.iter().map(|k| (k.to_string(), obj([("covered", 0.into()), ("total", 0.into())]))).collect()
        });
        for (k, v) in counts(&f["summary"], with_branches) {
            for field in ["covered", "total"] {
                let a = Num::of(&u[&k][field]).unwrap_or(Num::Int(0));
                let b = Num::of(&v[field]).ok_or(format!("error: a file's `{k}` count is not a number"))?;
                u[&k][field] = (a + b).value();
            }
        }
    }
    if !with_branches {
        for u in units.values_mut() {
            u.shift_remove("branches");
        }
    }
    let tool = if tool.is_empty() { "cargo-llvm-cov" } else { tool };
    Ok(obj([
        ("format", 1.into()),
        ("commit", commit),
        ("toolchain", or_none(toolchain)),
        ("run", run.map_or(Value::Null, Value::from)),
        ("tool", tool.into()),
        ("totals", Value::Object(counts(totals, with_branches))),
        ("units", Value::Object(units.into_iter().map(|(k, v)| (k, Value::Object(v))).collect())),
    ]))
}

fn workspace_packages() -> Result<Vec<(String, String)>> {
    let meta = super::cargo_metadata()?;
    Ok(meta["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let dir = Path::new(p["manifest_path"].as_str()?).parent()?.to_string_lossy().into_owned();
            Some((p["name"].as_str()?.to_string(), dir))
        })
        .collect())
}

pub fn main(input: &Path, output: &Path, tool: &str, toolchain: &str) -> Result<()> {
    let text = std::fs::read_to_string(input).map_err(|e| format!("error: {}: {e}", input.display()))?;
    let llvm: Value = serde_json::from_str(&text).map_err(|e| format!("error: {}: {e}", input.display()))?;
    let report = convert(&llvm, &workspace_packages()?, github_sha(), toolchain, run_url(), tool)?;
    super::write(output, &report, true)?;
    let t = report["totals"].get("lines").cloned().unwrap_or(Value::Object(Map::new()));
    let get = |k: &str| t.get(k).map_or("None".to_string(), py_str);
    let n = report["units"].as_object().map_or(0, Map::len);
    println!("wrote {}: {n} crates, lines {}/{}", output.display(), get("covered"), get("total"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn summ(lc: i64, lt: i64, fc: i64, ft: i64, bc: i64, bt: i64) -> Value {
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
        let r =
            convert(&llvm, &pkgs(), "sha".into(), "rustc 1", Some("http://run".into()), "cargo-llvm-cov 0.6").unwrap();
        assert_eq!(
            r["totals"],
            json!({"lines": {"covered": 23, "total": 29}, "functions": {"covered": 12, "total": 14}})
        );
        assert_eq!(r["units"].as_object().unwrap().keys().collect::<Vec<_>>(), ["a", "a-extra"]);
        assert_eq!(r["units"]["a"]["lines"], json!({"covered": 11, "total": 17}));
        assert_eq!(r["units"]["a"]["functions"], json!({"covered": 2, "total": 4}));
        assert!(r["units"]["a"].get("branches").is_none());
        assert_eq!((&r["format"], &r["commit"], &r["tool"]), (&json!(1), &json!("sha"), &json!("cargo-llvm-cov 0.6")));
    }

    #[test]
    fn branches_when_present() {
        let l = json!({"data": [{"files": [{"filename": "/w/crates/a/src/lib.rs", "summary": summ(1, 1, 1, 1, 2, 4)}],
                                 "totals": summ(1, 1, 1, 1, 2, 4)}]});
        let r = convert(&l, &pkgs(), Value::Null, "", None, "").unwrap();
        assert_eq!(r["totals"]["branches"], json!({"covered": 2, "total": 4}));
        assert_eq!(r["units"]["a"]["branches"], json!({"covered": 2, "total": 4}));
    }
}
