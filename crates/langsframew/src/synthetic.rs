//! A synthetic dataset in the real format, for the site's performance
//! budget. `scale` multiplies both versions and metrics. Reports are
//! generated in the collector's input shapes and pushed through its own
//! normalisers and writers, so the format can't drift.
//!
//! Every draw is the one `synthetic.py` made, in its order, so the dataset is
//! byte for byte the one it wrote.

use crate::collect::git::Tag;
use crate::collect::normalise::{self, normaliser};
use crate::collect::publish::{Meta, manifest_entry, publish_source, reset_out, write_manifest};
use crate::collect::{UNRELEASED, Version};
use crate::py::{float_value, obj, round_f};
use crate::pyrandom::Random;
use chrono::{DateTime, Utc};
use indexmap::IndexMap;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::Path;

const RELEASES: [&str; 3] = ["0.1.0", "0.2.0", "0.3.0"]; // then unreleased
const US_PER_HOUR: i64 = 3_600_000_000;

/// 2026-01-01T09:00:00Z, in microseconds.
fn start() -> i64 {
    DateTime::parse_from_rfc3339("2026-01-01T09:00:00Z").unwrap().timestamp_micros()
}

fn fmt(us: i64) -> String {
    DateTime::<Utc>::from_timestamp_micros(us).unwrap().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// `timedelta(hours=h)` in microseconds, rounded as CPython rounds it.
fn hours_us(h: f64) -> i64 {
    let int_part = h.trunc();
    let frac = h - int_part;
    let mut sum = int_part as i64 * US_PER_HOUR;
    if frac == 0.0 {
        return sum;
    }
    let prod = frac * US_PER_HOUR as f64;
    let whole = prod.trunc();
    let leftover = prod - whole;
    sum += whole as i64;
    if leftover != 0.0 {
        let mut us = leftover.round();
        if (us - leftover).abs() == 0.5 {
            let odd = (sum & 1) as f64;
            us = 2.0 * ((leftover + odd) * 0.5).round() - odd;
        }
        sum += us as i64;
    }
    sum
}

/// `n` (id, commit, date, cycle) rows: three released cycles then unreleased.
/// `(id, commit, date, cycle)`.
type Rows = Vec<(String, String, String, String)>;

fn timeline(n: usize, step_hours: f64, rng: &mut Random) -> (Rows, HashMap<String, Tag>) {
    let mut dates = Vec::with_capacity(n);
    let mut t = start();
    for _ in 0..n {
        t += hours_us(step_hours * (0.5 + rng.random()));
        dates.push(t);
    }
    let bounds = [(n * 3 / 10).max(1), (n * 5 / 10).max(2), (n * 7 / 10).max(3)];
    let mut tags = HashMap::new();
    for (k, v) in RELEASES.iter().enumerate() {
        let date = fmt(dates[bounds[k].min(n) - 1] + 5 * 60_000_000);
        tags.insert(v.to_string(), Tag { name: format!("v{v}"), version: v.to_string(), commit: String::new(), date });
    }
    let mut rows = Vec::with_capacity(n);
    for (i, d) in dates.iter().enumerate() {
        let cycle = (0..3).find(|&k| i < bounds[k]).map_or(UNRELEASED, |k| RELEASES[k]);
        let id = rng.getrandbits_hex(160);
        let commit = rng.getrandbits_hex(160);
        rows.push((id, commit, fmt(*d), cycle.to_string()));
    }
    (rows, tags)
}

struct Emitter<'a> {
    out: &'a Path,
    entries: Vec<Value>,
}

impl Emitter<'_> {
    #[allow(clippy::too_many_arguments)]
    fn emit(
        &mut self,
        (id, kind, title, branch, matrix): (&str, &str, &str, &str, Option<&str>),
        rows: &Rows,
        tags: &HashMap<String, Tag>,
        mut make_report: impl FnMut(usize, &str, &str) -> Value,
        features: Option<&Map<String, Value>>,
        ledger: Option<&[Map<String, Value>]>,
    ) -> std::io::Result<()> {
        let mut versions = Vec::new();
        for (i, (vid, commit, date, cycle)) in rows.iter().enumerate() {
            let rep = make_report(i, commit, date);
            let mut norm = if kind == "ci" {
                normalise::run(&rep)
            } else {
                normaliser(kind)(&rep).expect("a synthetic report normalises")
            };
            norm.commit = Some(commit.clone());
            versions.push(Version::new(vid.clone(), commit.clone(), date.clone(), cycle.clone(), norm));
        }
        let meta = Meta {
            id: id.into(),
            kind: kind.into(),
            title: title.into(),
            repo: "syn".into(),
            repo_url: "https://example.invalid/syn".into(),
            branch: branch.into(),
            path: "report.json".into(),
            matrix: matrix.map_or(Value::Null, Value::from),
        };
        let index = publish_source(self.out, &meta, &mut versions, tags, features, ledger)?;
        self.entries.push(manifest_entry(&meta, Ok(index)));
        Ok(())
    }
}

fn int(x: f64) -> i64 {
    x.trunc() as i64
}

pub fn build(out: &Path, scale: usize) -> std::io::Result<()> {
    let mut rng = Random::new(7);
    reset_out(out)?;
    let mut em = Emitter { out, entries: Vec::new() };

    // bench: ~170 metrics x ~50 versions; every third family is a payload-size one
    let (rows, tags) = timeline(50 * scale, 8.0, &mut rng);
    let sizes = [16, 256, 4096];
    let ids: Vec<String> =
        (0..170 * scale).map(|m| format!("suite{}/bench{}/{}", m / 18, (m % 18) / 3, sizes[m % 3])).collect();
    let mut base: Vec<i64> = ids.iter().map(|_| rng.randint(300, 90000)).collect();
    let born: Vec<usize> =
        ids.iter().map(|_| if rng.random() < 0.85 { 0 } else { rng.randrange(rows.len()) }).collect();
    {
        let rng = &mut rng;
        let base = &mut base;
        let bench = |i: usize, commit: &str, _: &str| {
            let mut benches = Map::new();
            for (m, bid) in ids.iter().enumerate() {
                if i >= born[m] {
                    // Instruction counts are deterministic: they move in steps when
                    // the code changes. The runtime's history moves ~7% of values
                    // per version; 10% keeps the budget test a little pessimistic.
                    if rng.random() < 0.10 {
                        base[m] = 10.max(int(base[m] as f64 * (1.0 + rng.uniform(-0.02, 0.025))));
                    }
                    benches.insert(bid.clone(), json!({"ir": base[m]}));
                }
            }
            json!({"commit": commit, "toolchain": "rustc 1.98.0 (synthetic)", "benches": benches})
        };
        em.emit(("syn-bench", "bench", "Synthetic bench", "reports", None), &rows, &tags, bench, None, None)?;
    }

    // fuzz: ~7 targets + 8 properties x ~15 versions
    let (rows, tags) = timeline(15 * scale, 24.0, &mut rng);
    let targets: Vec<String> = (0..7 * scale).map(|t| format!("target_{t}")).collect();
    let props: Vec<String> = (0..8 * scale).map(|p| format!("property_{p}")).collect();
    {
        let rng = &mut rng;
        let fuzz = |_: usize, commit: &str, date: &str| {
            let mut t = Map::new();
            for name in &targets {
                if rng.random() < 0.03 {
                    t.insert(name.clone(), json!({"error": "build failed"}));
                } else {
                    let executions = rng.randint(1_000_000, 100_000_000);
                    let corpus = rng.randint(40, 40000);
                    let findings = (rng.random() < 0.02) as i64;
                    t.insert(
                        name.clone(),
                        json!({"seconds": 601, "executions": executions, "corpus": corpus, "findings": findings}),
                    );
                }
            }
            let mut properties = Map::new();
            for p in &props {
                properties.insert(p.clone(), (if rng.random() < 0.03 { "fail" } else { "pass" }).into());
            }
            json!({"commit": commit, "toolchain": "nightly (synthetic)", "date": date, "run": null,
                   "targets": t, "proptest": {"cases": 100000, "properties": properties}})
        };
        em.emit(("syn-fuzz", "fuzz", "Synthetic fuzz", "reports", None), &rows, &tags, fuzz, None, None)?;
    }

    // conformance: two wire sources (1 subject) and one codegen (2 subjects)
    let mut states = vec!["supported"; 8];
    states.extend(["partial", "ignored", "unsupported"]);
    let feats: Vec<String> = (0..20 * scale).map(|f| format!("feature-{f}")).collect();
    let ladder = ["builds", "passes", "fuzzed"];
    let mut features = Map::new();
    for (k, f) in feats.iter().enumerate() {
        features.insert(
            f.clone(),
            obj([
                ("title", f.replace('-', " ").into()),
                ("description", format!("synthetic {f}").into()),
                ("requires", if k % 2 == 1 { "passes".into() } else { Value::Null }),
                ("levels", json!(ladder)),
            ]),
        );
    }
    let wire_b = json!({"target": "thumbv6m-none-eabi"});
    for (sid, title, subjects, matrix, axes) in [
        ("syn-wire-a", "Synthetic runtime A", vec!["a"], "wire", None),
        ("syn-wire-b", "Synthetic runtime B", vec!["b"], "wire", Some(&wire_b)),
        ("syn-codegen", "Synthetic generators", vec!["rust", "typescript"], "codegen", None),
    ] {
        let (rows, tags) = timeline(20 * scale, 20.0, &mut rng);
        let ack = obj([
            ("kind", "acknowledged".into()),
            ("subject", subjects[0].into()),
            ("feature", feats[2].as_str().into()),
            ("pr", 42.into()),
            ("commit", Value::Null),
            ("reason", "claimed before it was tested".into()),
            ("version", (rows.len() / 2).into()),
        ]);
        let ack = vec![ack.as_object().unwrap().clone()];
        // Generator-shaped reports, or claims reports with levels when `axes` is given.
        let mut cur: IndexMap<&str, IndexMap<&String, &str>> = IndexMap::new();
        for s in &subjects {
            cur.insert(s, feats.iter().map(|f| (f, *rng.choice(&states))).collect());
        }
        let mut lvl: IndexMap<&str, IndexMap<&String, &str>> = IndexMap::new();
        for s in &subjects {
            lvl.insert(s, feats.iter().map(|f| (f, *rng.choice(&ladder))).collect());
        }
        let rng = &mut rng;
        let make = |_: usize, commit: &str, _: &str| {
            for s in &subjects {
                for f in &feats {
                    if rng.random() < 0.01 {
                        cur[s][f] = *rng.choice(&states);
                    }
                    if rng.random() < 0.01 {
                        lvl[s][f] = *rng.choice(&ladder);
                    }
                }
            }
            match axes {
                None => {
                    let gens: Vec<Value> = subjects
                        .iter()
                        .map(|s| {
                            let support: Map<String, Value> = feats
                                .iter()
                                .map(|f| (f.clone(), json!({"state": cur[s][f], "proven_by": [format!("{f}/b"), format!("{f}/a")], "note": null})))
                                .collect();
                            json!({"name": s, "support": support})
                        })
                        .collect();
                    json!({"generators": gens})
                }
                Some(axes) => {
                    let subs: Vec<Value> = subjects
                        .iter()
                        .map(|s| {
                            let claims: Map<String, Value> = feats
                                .iter()
                                .map(|f| (f.clone(), json!({"state": cur[s][f], "level": lvl[s][f], "proven_by": [format!("{f}/a")]})))
                                .collect();
                            json!({"name": s, "axes": axes, "claims": claims})
                        })
                        .collect();
                    json!({"format": 1, "commit": commit, "subjects": subs})
                }
            }
        };
        em.emit((sid, "conformance", title, "main", Some(matrix)), &rows, &tags, make, Some(&features), Some(&ack))?;
    }

    // A second bench source (a "TypeScript" runtime): ~60% of syn-bench's keys at 2-8x
    // their values, plus keys of its own, over fewer versions. Drawn last so the
    // other sources' data doesn't move.
    let (rows, tags) = timeline((20 * scale).max(3), 16.0, &mut rng);
    let shared: Vec<usize> = (0..ids.len()).filter(|_| rng.random() < 0.6).collect();
    let factor: Vec<f64> = shared.iter().map(|_| rng.uniform(2.0, 8.0)).collect();
    let own: Vec<String> =
        (0..(40 * scale).max(10)).map(|m| format!("ts{}/own{}/{}", m / 6, m % 6, sizes[m % 3])).collect();
    let own_base: Vec<i64> = own.iter().map(|_| rng.randint(500, 400000)).collect();
    let mut ts_base: IndexMap<String, i64> =
        shared.iter().zip(&factor).map(|(&m, f)| (ids[m].clone(), int(base[m] as f64 * f))).collect();
    ts_base.extend(own.iter().cloned().zip(own_base.iter().copied()));
    // Format 2: the interpreter-only count and the optimising tier's (cheaper).
    let opt: Vec<f64> = ts_base.keys().map(|_| rng.uniform(0.2, 0.5)).collect();
    {
        let rng = &mut rng;
        let ts_base = &mut ts_base;
        let bench_ts = |_: usize, commit: &str, _: &str| {
            // Like the Rust one, counts move in steps, a tenth of them per version.
            let mut benches = Map::new();
            for (k, (name, v)) in ts_base.iter_mut().enumerate() {
                if rng.random() < 0.10 {
                    *v = 10.max(int(*v as f64 * (1.0 + rng.uniform(-0.02, 0.025))));
                }
                // Like the real TypeScript report: each tier's run-to-run spread.
                let s1 = float_value(round_f(rng.uniform(0.0, 4e-6), 6));
                let s2 = float_value(round_f(rng.uniform(0.0, 4e-6), 6));
                benches.insert(
                    name.clone(),
                    json!({"instructions": {"value": *v, "spread": s1},
                           "instructions-opt": {"value": 10.max(int(*v as f64 * opt[k])), "spread": s2}}),
                );
            }
            json!({"commit": commit, "toolchain": "node 22 (synthetic)", "benches": benches})
        };
        em.emit(("syn-bench-ts", "bench", "Synthetic TS bench", "reports", None), &rows, &tags, bench_ts, None, None)?;
    }

    // size / compile / coverage / ci, drawn after everything else so the
    // sources above don't move.
    let (rows, tags) = timeline(20 * scale, 12.0, &mut rng);
    let mut arts12 = Vec::new();
    for p in ["ffi", "cli", "wasm", "lib"] {
        for t in ["x86_64-linux-release", "aarch64-linux-release", "wasm32-release"] {
            arts12.push(format!("{p}/{t}"));
        }
    }
    let arts: Vec<String> = (0..scale)
        .flat_map(|k| arts12[..6].iter().map(move |a| if scale > 1 { format!("{a}/v{k}") } else { a.clone() }))
        .collect();
    let mut sz: IndexMap<String, i64> = IndexMap::new();
    for a in &arts {
        let v = rng.randint(200_000, 9_000_000);
        sz.insert(a.clone(), v);
    }
    {
        let rng = &mut rng;
        let size = |_: usize, commit: &str, _: &str| {
            for a in &arts {
                if rng.random() < 0.2 {
                    sz[a] = 1000.max(int(sz[a] as f64 * (1.0 + rng.uniform(-0.03, 0.04))));
                }
            }
            let artifacts: Map<String, Value> =
                sz.iter().map(|(a, v)| (a.clone(), json!({"bytes": v, "gzip_bytes": int(*v as f64 * 0.38)}))).collect();
            json!({"commit": commit, "toolchain": "rustc 1.98.0 (synthetic)", "run": null, "artifacts": artifacts})
        };
        em.emit(("syn-size", "size", "Synthetic size", "reports", None), &rows, &tags, size, None, None)?;
    }

    let (rows, tags) = timeline(20 * scale, 14.0, &mut rng);
    let crates: Vec<String> = (0..8 * scale).map(|c| format!("crate-{c}")).collect();
    let mut ct: IndexMap<String, f64> = IndexMap::new();
    for c in &crates {
        let v = rng.uniform(1.0, 40.0);
        ct.insert(c.clone(), v);
    }
    {
        let rng = &mut rng;
        let compile = |_: usize, commit: &str, _: &str| {
            for c in &crates {
                ct[c] = 0.2f64.max(ct[c] * (1.0 + rng.uniform(-0.15, 0.15)));
            }
            let total = crate::py::sum(ct.values().map(|v| crate::py::Num::Float(*v))).f() * 0.7;
            let units: Map<String, Value> =
                ct.iter().map(|(c, v)| (c.clone(), json!({"seconds": float_value(round_f(*v, 2))}))).collect();
            json!({"commit": commit, "toolchain": "nightly (synthetic)", "run": null,
                   "runner": "github-hosted", "profile": "release",
                   "total_seconds": float_value(total), "units": units})
        };
        em.emit(("syn-compile", "compile", "Synthetic compile", "reports", None), &rows, &tags, compile, None, None)?;
    }

    let (rows, tags) = timeline(20 * scale, 14.0, &mut rng);
    let units: Vec<String> = (0..6 * scale).map(|u| format!("unit-{u}")).collect();
    let tot: Vec<i64> = units.iter().map(|_| rng.randint(200, 5000)).collect();
    let mut cov: Vec<f64> = units.iter().map(|_| rng.uniform(0.5, 0.95)).collect();
    {
        let rng = &mut rng;
        let coverage = |_: usize, commit: &str, _: &str| {
            for c in cov.iter_mut() {
                *c = 0.99f64.min(0.2f64.max(*c + rng.uniform(-0.02, 0.02)));
            }
            let kinds = [("lines", 1.0), ("functions", 0.1), ("branches", 0.3)];
            let per: Vec<Vec<(i64, i64)>> = (0..units.len())
                .map(|u| kinds.iter().map(|(_, f)| (int(tot[u] as f64 * f * cov[u]), int(tot[u] as f64 * f))).collect())
                .collect();
            let mut totals = Map::new();
            for (k, (name, _)) in kinds.iter().enumerate() {
                let covered: i64 = per.iter().map(|p| p[k].0).sum();
                let total: i64 = per.iter().map(|p| p[k].1).sum();
                totals.insert(name.to_string(), json!({"covered": covered, "total": total}));
            }
            let per_unit: Map<String, Value> = units
                .iter()
                .enumerate()
                .map(|(u, name)| {
                    let c: Map<String, Value> = kinds
                        .iter()
                        .enumerate()
                        .map(|(k, (n, _))| (n.to_string(), json!({"covered": per[u][k].0, "total": per[u][k].1})))
                        .collect();
                    (name.clone(), Value::Object(c))
                })
                .collect();
            json!({"commit": commit, "toolchain": "nightly (synthetic)", "run": null,
                   "tool": "cargo-llvm-cov", "totals": totals, "units": per_unit})
        };
        em.emit(
            ("syn-coverage", "coverage", "Synthetic coverage", "reports", None),
            &rows,
            &tags,
            coverage,
            None,
            None,
        )?;
    }

    // ci: one version per run, each with a single workflow's values
    let (rows, tags) = timeline((60 * scale).min(1000), 3.0, &mut rng); // the collector keeps 1000 runs at most
    let flows = [
        ("ci", "push"),
        ("lint", "push"),
        ("fuzz", "schedule"),
        ("bench", "schedule"),
        ("docs", "push"),
        ("release", "workflow_dispatch"),
    ];
    {
        let rng = &mut rng;
        let ci = |i: usize, commit: &str, date: &str| {
            let (name, event) = flows[i % flows.len()];
            let start = DateTime::parse_from_rfc3339(date).unwrap().timestamp_micros();
            let secs = int(rng.uniform(60.0, 900.0) * if name == "fuzz" { 3.0 } else { 1.0 });
            let end = fmt(start + secs * 1_000_000);
            let failed = rng.random() < 0.08;
            let attempt = if rng.random() < 0.05 { 2 } else { 1 };
            json!({"id": 10_000 + i, "name": name, "head_sha": commit, "event": event,
                   "conclusion": if failed { "failure" } else { "success" },
                   "run_attempt": attempt, "run_started_at": date, "created_at": date,
                   "updated_at": end, "html_url": format!("https://example.invalid/runs/{}", 10_000 + i)})
        };
        em.emit(("syn-ci", "ci", "Synthetic CI", "main", None), &rows, &tags, ci, None, None)?;
    }

    write_manifest(
        out,
        &em.entries,
        &json!({"title": "Synthetic Observatory", "baseline": {"source": "syn-bench", "name": "Rust"}}),
        &json!([{"id": "wire", "description": "Wire features × runtimes."},
                {"id": "codegen", "description": "Generator features × target languages."}]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timedelta_hours_as_python() {
        // timedelta(hours=8 * (0.5 + 0.32383276483316237)) // timedelta(microseconds=1)
        assert_eq!(hours_us(8.0 * (0.5 + 0.32383276483316237)), 23_726_383_627);
    }
}
