//! One `bench` or `size` report from several of the same commit (DATA.md,
//! "Targets"): what each measured on a machine of its own, such as a target's
//! numbers, under the same benchmarks and artifacts.

//
use std::path::PathBuf;

//
use crate::Result;

//
use serde_json::{Map, Value};

#[derive(clap::Args)]
pub struct Args {
    #[arg(long)]
    pub output: PathBuf,

    /// The reports, of one kind, commit and toolchain. No two have a different value for the same number.
    #[arg(required = true)]
    pub reports: Vec<PathBuf>,
}

pub fn main(a: &Args) -> Result<()> {
    let read = |path: &PathBuf| {
        let bad = |e: &dyn std::fmt::Display| format!("error: {}: {e}", path.display());
        let raw = std::fs::read(path).map_err(|e| bad(&e))?;
        let report: Map<String, Value> = serde_json::from_slice(&raw).map_err(|e| bad(&e))?;

        Ok((path.display().to_string(), report))
    };
    let reports = a.reports.iter().map(read).collect::<Result<Vec<_>>>()?;
    let n = reports.len();
    let merged = merge(reports)?;

    super::write(&a.output, &merged)?;
    println!("wrote {}: {n} reports merged", a.output.display());

    Ok(())
}

/// The reports as one, each with the name errors call it by. `run` is the first's.
fn merge(reports: Vec<(String, Map<String, Value>)>) -> Result<Value> {
    let mut reports = reports.into_iter();
    let (first, mut out) = reports.next().ok_or("error: no reports to merge")?;
    let numbers = ["benches", "artifacts"]
        .into_iter()
        .find(|k| out.get(*k).is_some_and(Value::is_object))
        .ok_or_else(|| format!("error: {first}: neither a bench nor a size report"))?;

    for (name, report) in reports {
        // Another commit or compiler is another version, not another target.
        for k in ["format", "commit", "toolchain"] {
            let of = |r: &Map<String, Value>| r.get(k).cloned().unwrap_or_default();
            let (a, b) = (of(&out), of(&report));
            if a != b {
                return Err(format!("error: {first} and {name} differ in `{k}`: {a} and {b}"));
            }
        }

        if !report.get(numbers).is_some_and(Value::is_object) {
            return Err(format!("error: {name} has no `{numbers}`, which {first} has: merge reports of one kind"));
        }

        for (k, v) in report {
            if k != "run" {
                add(&mut out, k, v, "").map_err(|at| format!("error: {name} has another {at} than those before it"))?;
            }
        }
    }

    Ok(Value::Object(out))
}

/// Put `v` in `into` as `k`: an object's entries beside those already there,
/// anything else only where there is none, or the same. The error is where two
/// differ.
fn add(into: &mut Map<String, Value>, k: String, v: Value, within: &str) -> std::result::Result<(), String> {
    let at = format!("{within}{k}");

    match (into.get_mut(&k), v) {
        (None, v) => {
            into.insert(k, v);
        }
        (Some(Value::Object(ours)), Value::Object(theirs)) => {
            for (k, v) in theirs {
                add(ours, k, v, &format!("{at} → "))?;
            }
        }
        (Some(ours), theirs) if *ours == theirs => {}
        _ => return Err(format!("`{at}`")),
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn merged(reports: &[Value]) -> Result<Value> {
        let named = |(i, r): (usize, &Value)| (format!("r{i}"), r.as_object().unwrap().clone());

        merge(reports.iter().enumerate().map(named).collect())
    }

    fn bench(run: &str, benches: Value) -> Value {
        json!({"format": 2, "commit": "c", "toolchain": "rustc 1", "run": run, "benches": benches})
    }

    #[test]
    fn targets_of_one_commit() {
        let x86 = bench("1", json!({"a": {"instructions": {"value": 10}, "wall_ns": {"value": 3, "runner": "gh"}}}));
        let arm = bench(
            "2",
            json!({"a": {"instructions": {"targets": {"aarch64-linux": {"value": 12}}}},
                   "b": {"instructions": {"targets": {"aarch64-linux": {"value": 5}}}}}),
        );
        let wasm = bench("3", json!({"a": {"instructions": {"targets": {"wasm32": {"value": 20}}}}}));

        assert_eq!(
            merged(&[x86.clone(), arm, wasm]).unwrap(),
            bench(
                "1",
                json!({"a": {"instructions": {"value": 10, "targets": {"aarch64-linux": {"value": 12}, "wasm32": {"value": 20}}},
                             "wall_ns": {"value": 3, "runner": "gh"}},
                       "b": {"instructions": {"targets": {"aarch64-linux": {"value": 5}}}}})
            )
        );
        assert_eq!(merged(std::slice::from_ref(&x86)).unwrap(), x86);
    }

    #[test]
    fn artifacts_too() {
        let of = |artifacts: Value| json!({"format": 1, "commit": "c", "toolchain": null, "run": null, "artifacts": artifacts});
        let r = merged(&[
            of(json!({"cli": {"targets": {"a": {"bytes": 1}}}})),
            of(json!({"cli": {"targets": {"b": {"bytes": 2}}}})),
        ]);
        assert_eq!(r.unwrap(), of(json!({"cli": {"targets": {"a": {"bytes": 1}, "b": {"bytes": 2}}}})));
    }

    #[test]
    fn what_cannot_be_one_report() {
        let a = bench("1", json!({"a": {"instructions": {"value": 10}}}));
        let with = |k: &str, v: Value| {
            let mut r = a.clone();
            r[k] = v;

            r
        };
        let e = |b: Value| merged(&[a.clone(), b]).unwrap_err();

        assert_eq!(e(with("commit", json!("d"))), r#"error: r0 and r1 differ in `commit`: "c" and "d""#);
        assert!(e(with("toolchain", json!("rustc 2"))).contains("differ in `toolchain`"));
        assert!(e(with("format", json!(1))).contains("differ in `format`"));
        assert_eq!(
            e(with("benches", json!({"a": {"instructions": {"value": 11}}}))),
            "error: r1 has another `benches → a → instructions → value` than those before it"
        );
        let size = json!({"format": 2, "commit": "c", "toolchain": "rustc 1", "artifacts": {}});
        assert!(e(size).contains("merge reports of one kind"));
        assert!(
            merged(&[json!({"format": 2, "units": {}})]).unwrap_err().contains("neither a bench nor a size report")
        );
    }
}
