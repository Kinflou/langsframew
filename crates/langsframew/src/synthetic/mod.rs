//! The site's test data: a made-up dataset in the format the collector
//! writes (DATA.md), for the site's performance budget. Nothing here is real
//! data, and nothing reads it but the site.
//!
//! `langsframew synthetic --scale N --out <dir>` writes it at N times today's
//! size, in versions and metrics. The site's workflow writes it at ×10 into
//! `site/static/data`, and `npm run test:budget` (site/tests/budget.spec.ts)
//! holds the production build to its budget against it: first paint, the
//! initial data's gzipped size, and switching what a comparison compares.
//!
//! Every kind of source is in it, with the cases the site draws: renames and
//! retired features, parents and parts, features not yet applicable, a role taken midway, levels
//! lowered for stale or failing fuzzing, contradicted and weakened claims,
//! bench limits that change and the steps beyond them, and components. Reports are made in the collector's input shapes and go
//! through its own normalisers, verdicts and writers, so the dataset can't
//! drift from the real format. A fixed seed makes it the same on every run.

mod emit;
mod rng;
mod timeline;

//
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

//
use crate::collect::UNRELEASED;
use crate::collect::catalog::{Catalog, Check, Feature, Features, Limits, Role, Roles};
use crate::collect::config::Component;
use crate::collect::normalise;
use crate::collect::publish::{reset_out, write_manifest};
use emit::{Emitter, Evidence, Ledger};
use rng::{Rng, drift, spread};
use timeline::{fmt, timeline};

//
use chrono::DateTime;
use serde_json::{Map, Value, json};

const RELEASES: [&str; 3] = ["0.1.0", "0.2.0", "0.3.0"]; // then unreleased

const NONE: Evidence = (Value::Null, None);

pub fn build(out: &Path, scale: usize) -> std::io::Result<()> {
    let rng = &mut Rng(7);
    reset_out(out)?;

    let mut em = Emitter { out, entries: Vec::new() };
    let sizes = [16, 256, 4096];

    // bench: ~170 metrics x ~50 versions; every third family is a payload-size one
    let ids: Vec<String> =
        (0..170 * scale).map(|m| format!("suite{}/bench{}/{}", m / 18, (m % 18) / 3, sizes[m % 3])).collect();
    let mut base: Vec<i64> = ids.iter().map(|_| rng.int(300, 90000)).collect();
    let tl = timeline(50 * scale, 8.0, rng);
    let born: Vec<usize> =
        ids.iter().map(|_| if rng.chance(0.85) { 0 } else { rng.int(0, tl.0.len() as i64 - 1) as usize }).collect();

    // Its ledger names limits from a tenth of the way in (no steps before), and loosens them later.
    let n = tl.0.len();
    let limits = [(n / 10, 1.0), (n * 7 / 10, 2.0)].map(|(from, p)| (from, Limits::from([("instructions".into(), p)])));
    em.emit(
        ("syn-bench", "bench", "Synthetic bench", None),
        &tl,
        Some(Ledger::Bench(&limits)),
        NONE,
        |i, commit, _| {
            let mut benches = Map::new();
            for (m, bid) in ids.iter().enumerate().filter(|(m, _)| i >= born[*m]) {
                base[m] = drift(rng, base[m]);
                benches.insert(bid.clone(), json!({"ir": base[m]}));
            }

            json!({"commit": commit, "toolchain": "rustc (synthetic)", "benches": benches})
        },
    )?;

    // a second bench source (a "TypeScript" runtime): ~60% of the keys at 2-8x, plus its own,
    // in format 2 with an optimising tier and each one's spread
    let mut ts: Vec<(String, i64, f64)> = Vec::new();

    for (id, b) in ids.iter().zip(&base) {
        if rng.chance(0.6) {
            ts.push((id.clone(), (*b as f64 * rng.uniform(2.0, 8.0)) as i64, rng.uniform(0.2, 0.5)));
        }
    }

    for m in 0..(40 * scale).max(10) {
        ts.push((format!("ts{}/own{}/{}", m / 6, m % 6, sizes[m % 3]), rng.int(500, 400000), rng.uniform(0.2, 0.5)));
    }

    let tl = timeline((20 * scale).max(3), 16.0, rng);
    em.emit(("syn-bench-ts", "bench", "Synthetic TS bench", None), &tl, None, NONE, |_, commit, _| {
        let mut benches = Map::new();
        for (name, v, opt) in ts.iter_mut() {
            *v = drift(rng, *v);
            let opt_v = 10.max((*v as f64 * *opt) as i64);
            let mut metrics = json!({"instructions": {"value": *v, "spread": spread(rng)},
                                     "instructions-opt": {"value": opt_v, "spread": spread(rng)}});
            // Its own benchmarks on a second target too, beside the counts without one.
            if name.starts_with("ts") {
                metrics["instructions"]["targets"] = json!({"aarch64-linux": {"value": *v * (9 + *v % 5) / 10}});
            }

            benches.insert(name.clone(), metrics);
        }

        json!({"commit": commit, "toolchain": "node (synthetic)", "benches": benches})
    })?;

    // fuzz: ~7 targets + 8 properties x ~15 versions
    let tl = timeline(15 * scale, 24.0, rng);
    let fuzz = em.emit(("syn-fuzz", "fuzz", "Synthetic fuzz", None), &tl, None, NONE, |_, commit, date| {
        let mut targets = Map::new();
        for t in 0..7 * scale {
            let v = if rng.chance(0.03) {
                json!({"error": "build failed"})
            } else {
                json!({"seconds": 601, "executions": rng.int(1_000_000, 100_000_000), "corpus": rng.int(40, 40000),
                       "findings": rng.chance(0.02) as i64})
            };
            targets.insert(format!("target_{t}"), v);
        }
        let props: Map<String, Value> = (0..8 * scale)
            .map(|p| (format!("property_{p}"), json!(if rng.chance(0.03) { "fail" } else { "pass" })))
            .collect();

        json!({"commit": commit, "toolchain": "nightly (synthetic)", "date": date, "run": null, "targets": targets,
               "proptest": {"cases": 100000, "properties": props}})
    })?;

    // conformance: two wire sources (1 subject) and one codegen (2 subjects)
    let states = [
        "supported",
        "supported",
        "supported",
        "supported",
        "supported",
        "supported",
        "partial",
        "ignored",
        "unsupported",
    ];

    // `fuzzed` is checked against the fuzz source, no more than three days old; every fourth feature
    // requires it, every other one `passes`; every sixth names its tests, `<feature>/*` (a, b and c)
    let ladder = ["builds", "passes", "fuzzed"];
    let feats: Vec<String> = (0..20 * scale).map(|f| format!("group-{}/feature-{f}", f / 5)).collect();
    let checks = BTreeMap::from([("fuzzed".to_string(), Check { within: Some(3) })]);
    let mut features: Features = feats
        .iter()
        .enumerate()
        .map(|(k, f)| {
            let requires = if k % 4 == 3 { Some("fuzzed") } else { (k % 2 == 1).then_some("passes") };
            let tested = k % 6 == 5;

            // Two features are newer than the first releases.
            let since = match k {
                17 => Some(RELEASES[2]),
                18 => Some(UNRELEASED),
                _ => None,
            };
            let feature = Feature {
                title: json!(f.rsplit('/').next().unwrap().replace('-', " ")),
                description: json!(format!("synthetic {f}")),
                requires: requires.map(str::to_string),
                levels: Some(ladder.map(str::to_string).to_vec()),
                checks: Some(checks.clone()),
                tests: tested.then(|| vec![format!("{f}/*")]),
                required: tested.then(|| ["a", "b", "c"].map(|t| format!("{f}/{t}")).to_vec()),
                since: since.map(str::to_string),
                replaces: (k == 1).then(|| vec![format!("{f}-old")]),
                // The second group's features are parts of `group-1`, the last of them optional.
                parent: (k / 5 == 1).then(|| "group-1".to_string()),
                optional: k == 9,
                retired: false,
            };

            (f.clone(), feature)
        })
        .collect();
    let group = json!("synthetic group-1: made of its features");
    features.insert("group-1".into(), Feature { title: json!("group 1"), description: group, ..Feature::default() });

    // A role that leaves out every fourth group.
    let outside = |k: usize| k / 5 % 4 == 3;
    let within = feats.iter().enumerate().filter(|(k, _)| !outside(*k)).map(|(_, f)| f.clone());
    let role = Role {
        title: json!("Core"),
        description: json!("synthetic: leaves every fourth group to its host"),
        features: within.chain(["group-1".to_string()]).collect::<BTreeSet<_>>(),
        replaces: None,
    };
    let catalog = Catalog { features, roles: Roles::from([("core".to_string(), role)]), releases: None };
    let features = &catalog.features;

    // Runtime A's claims name its fuzz targets (0-3) and benchmarks; runtime B has no fuzz source, so
    // its `fuzzed` claims are lowered; the generators' name targets 4-6. Every source renames the second
    // feature and retires `group-0/dropped`.
    let (targets_a, targets_gen): (Vec<String>, Vec<String>) =
        (0..7 * scale).map(|t| format!("target_{t}")).partition(|t| t[7..].parse::<usize>().unwrap() % 7 < 4);
    let benches_ts: Vec<String> = ts.iter().map(|(k, _, _)| k.clone()).collect();

    for (sid, title, subjects, matrix, axes, evidence, targets, benches) in [
        ("syn-wire-a", "Synthetic runtime A", &["a"][..], "wire", None, ("syn-fuzz", "syn-bench"), &targets_a, &ids),
        (
            "syn-wire-b",
            "Synthetic runtime B",
            &["b"][..],
            "wire",
            Some(json!({"target": "thumbv6m-none-eabi"})),
            ("", "syn-bench-ts"),
            &Vec::new(),
            &benches_ts,
        ),
        (
            "syn-wire-b-wasm",
            "Synthetic runtime B on wasm",
            &["b"][..],
            "wire",
            Some(json!({"target": "wasm32-unknown-unknown"})),
            ("", "syn-bench-ts"),
            &Vec::new(),
            &benches_ts,
        ),
        (
            "syn-codegen",
            "Synthetic generators",
            &["rust", "typescript"][..],
            "codegen",
            None,
            ("syn-fuzz", ""),
            &targets_gen,
            &Vec::new(),
        ),
    ] {
        let tl = timeline(20 * scale, 20.0, rng);
        let column = normalise::claims_column(Some(&json!(subjects[0])), axes.as_ref()).expect("a column");
        let ack = json!({"kind": "acknowledged", "subject": column, "feature": feats[2], "pr": 42, "commit": null,
                         "reason": "claimed before it was tested", "version": tl.0.len() / 2});

        // The umbrella claim on `group-1` goes once its parts are claimed instead.
        let split = json!({"kind": "acknowledged", "subject": column, "feature": "group-1", "pr": 43, "commit": null,
                           "reason": "claimed by its parts from here", "version": tl.0.len().div_ceil(4)});
        let ack = [ack, split].map(|a| a.as_object().expect("an object").clone());

        // Progress over the history: a claim is first listed at `from` (later groups later),
        // its evidence climbs the ladder, and now and then drops back (a regression) and recovers.
        let n = tl.0.len() as f64;
        let groups = feats.len().div_ceil(5) as f64;
        let mut claims: Vec<Vec<(&str, Option<usize>, usize)>> = subjects
            .iter()
            .map(|_| {
                (0..feats.len())
                    .map(|f| {
                        let from = ((f / 5) as f64 / groups * 0.6 + rng.uniform(0.0, 0.15)) * n;

                        (*rng.pick(&states), None, from as usize)
                    })
                    .collect()
            })
            .collect();
        fn named(id: &str) -> Option<&str> {
            (!id.is_empty()).then_some(id)
        }

        let ev = json!({"fuzz": named(evidence.0), "bench": named(evidence.1)});
        let fuzz = named(evidence.0).map(|_| fuzz.as_slice());
        em.emit(
            (sid, "conformance", title, Some(matrix)),
            &tl,
            Some(Ledger::Conformance(&catalog, &ack)),
            (ev, fuzz),
            |i, commit, _| {
                // The wasm runtime is checked against the release before its cycle's: it leaves out the
                // features added since, but for one claimed early (premature).
                let cycle = RELEASES.iter().position(|r| *r == tl.0[i].3).unwrap_or(RELEASES.len());
                let against = (sid == "syn-wire-b-wasm" && cycle > 0).then(|| RELEASES[cycle - 1]);
                let newer = |k: usize| match against {
                    Some(a) => features[&feats[k]].since.as_deref().is_some_and(|s| s == UNRELEASED || s > a),
                    None => false,
                };

                // Runtime B takes the role halfway: it drops what is outside it (regressed where it was
                // proven, else n/a), but for every fifth feature, still claimed (out-of-role).
                let role = sid == "syn-wire-b" && i as f64 >= n / 2.0;
                let mut subs = Vec::new();
                for (s, cs) in subjects.iter().zip(claims.iter_mut()) {
                    let mut claims = Map::new();
                    for (k, (f, (state, level, from))) in feats.iter().zip(cs.iter_mut()).enumerate() {
                        if i < *from || newer(k) && k != 17 || role && outside(k) && k % 5 != 0 {
                            continue;
                        }
                        if rng.chance(0.5 / n) {
                            *state = rng.pick(&states);
                        }
                        if rng.chance(0.8 / n) {
                            *level = Some(0);
                        } else if level.is_none_or(|l| l + 1 < ladder.len()) && rng.chance(6.0 / n) {
                            *level = Some(level.map_or(0, |l| l + 1));
                        }
                        let level = level.map(|l| ladder[l]);

                        // A feature with tests runs its third some time after it's listed; every seventh,
                        // from k = 2, now and then fails one (contradicted); from k = 4, drops one late on (weakened).
                        let mut proven_by = vec![format!("{f}/a"), format!("{f}/b")];
                        if k % 6 == 5 && i >= *from + 5 {
                            proven_by.push(format!("{f}/c"));
                        }
                        if k % 7 == 4 && i as f64 > n * 0.8 {
                            proven_by.pop();
                        }
                        let mut claim = json!({"state": state, "level": level, "proven_by": proven_by});
                        if k % 7 == 2 && *state == "supported" && rng.chance(0.2) {
                            claim["failing"] = json!([format!("{f}/b")]);
                        }

                        // Most claims at `fuzzed` name their targets, some none; every third names a benchmark.
                        if level == Some("fuzzed") && !targets.is_empty() && k % 5 != 4 {
                            claim["fuzzed_by"] =
                                json!([targets[k % targets.len()], format!("proptest/property_{}", k % 8)]);
                        }
                        if !benches.is_empty() && k % 3 == 0 {
                            claim["benched_by"] = json!([benches[k * 7 % benches.len()]]);
                        }

                        // The second feature was called `<id>-old` for the first third (a rename).
                        let id = if k == 1 && (i as f64) < n / 3.0 { format!("{f}-old") } else { f.clone() };
                        claims.insert(id, claim);
                    }

                    // `group-1` claimed directly for the first quarter, before its parts are (an umbrella test).
                    if (i as f64) < n / 4.0 {
                        claims.insert("group-1".into(), json!({"state": "supported"}));
                    }

                    // A feature the catalog dropped, claimed for the first half (retired).
                    if (i as f64) < n / 2.0 {
                        claims.insert("group-0/dropped".into(), json!({"state": "supported"}));
                    }
                    let mut subject = json!({"name": s, "claims": claims});
                    if let Some(axes) = &axes {
                        subject["axes"] = axes.clone();
                    }
                    if role {
                        subject["role"] = json!("core");
                    }
                    // The newest version's second generator is still the version before's.
                    if sid == "syn-codegen" && !subs.is_empty() && i > 0 && i + 1 == tl.0.len() {
                        subject["commit"] = json!(tl.0[i - 1].1);
                    }
                    subs.push(subject);
                }
                let mut rep = json!({"format": 1, "commit": commit, "subjects": subs});
                if let Some(a) = against {
                    rep["against"] = json!(a);
                }

                rep
            },
        )?;
    }

    // size: 2 artifacts per scale, each for 3 targets
    let mut sz = Vec::new();

    for k in 0..scale {
        for p in ["ffi", "cli"] {
            for t in ["x86_64-linux", "aarch64-linux", "wasm32"] {
                sz.push((format!("{p}/v{k}"), t, rng.int(200_000, 9_000_000)));
            }
        }
    }

    let tl = timeline(20 * scale, 12.0, rng);
    em.emit(("syn-size", "size", "Synthetic size", None), &tl, None, NONE, |_, commit, _| {
        let mut artifacts = json!({});
        for (a, t, v) in sz.iter_mut() {
            if rng.chance(0.2) {
                *v = 1000.max((*v as f64 * rng.uniform(0.97, 1.04)) as i64);
            }
            artifacts[a.as_str()]["targets"][*t] = json!({"bytes": *v, "gzip_bytes": (*v as f64 * 0.38) as i64});
        }

        json!({"commit": commit, "toolchain": "rustc (synthetic)", "run": null, "artifacts": artifacts})
    })?;

    // compile: 8 crates per scale
    let mut ct: Vec<f64> = (0..8 * scale).map(|_| rng.uniform(1.0, 40.0)).collect();
    let tl = timeline(20 * scale, 14.0, rng);
    em.emit(("syn-compile", "compile", "Synthetic compile", None), &tl, None, NONE, |_, commit, _| {
        for c in ct.iter_mut() {
            *c = 0.2f64.max(*c * rng.uniform(0.85, 1.15));
        }
        let units: Map<String, Value> = ct
            .iter()
            .enumerate()
            .map(|(i, v)| (format!("crate-{i}"), json!({"seconds": (v * 100.0).round() / 100.0})))
            .collect();

        json!({"commit": commit, "toolchain": "nightly (synthetic)", "run": null, "runner": "github-hosted",
               "profile": "release", "total_seconds": ct.iter().sum::<f64>() * 0.7, "units": units})
    })?;

    // coverage: 6 units per scale
    let mut cov: Vec<(i64, f64)> = (0..6 * scale).map(|_| (rng.int(200, 5000), rng.uniform(0.5, 0.95))).collect();
    let tl = timeline(20 * scale, 14.0, rng);
    em.emit(("syn-coverage", "coverage", "Synthetic coverage", None), &tl, None, NONE, |_, commit, _| {
        let kinds = [("lines", 1.0), ("functions", 0.1), ("branches", 0.3)];
        let mut totals = [(0, 0); 3];
        let mut units = Map::new();
        for (u, (tot, c)) in cov.iter_mut().enumerate() {
            *c = (*c + rng.uniform(-0.02, 0.02)).clamp(0.2, 0.99);
            let mut unit = Map::new();
            for (k, (name, f)) in kinds.iter().enumerate() {
                let (covered, total) = ((*tot as f64 * f * *c) as i64, (*tot as f64 * f) as i64);
                totals[k] = (totals[k].0 + covered, totals[k].1 + total);
                unit.insert(name.to_string(), json!({"covered": covered, "total": total}));
            }
            units.insert(format!("unit-{u}"), Value::Object(unit));
        }
        let totals: Map<String, Value> = kinds
            .iter()
            .zip(totals)
            .map(|((name, _), (c, t))| (name.to_string(), json!({"covered": c, "total": t})))
            .collect();

        json!({"commit": commit, "toolchain": "nightly (synthetic)", "run": null, "tool": "cargo-llvm-cov",
               "totals": totals, "units": units})
    })?;

    // ci: one version per run, each with a single workflow's values; the collector keeps 1000 runs at most
    let flows = [
        ("ci", "push"),
        ("lint", "push"),
        ("fuzz", "schedule"),
        ("bench", "schedule"),
        ("docs", "push"),
        ("release", "workflow_dispatch"),
    ];
    let tl = timeline((60 * scale).min(1000), 3.0, rng);
    em.emit(("syn-ci", "ci", "Synthetic CI", None), &tl, None, NONE, |i, commit, date| {
        let (name, event) = flows[i % flows.len()];
        let start = DateTime::parse_from_rfc3339(date).expect("a date").timestamp();
        let secs = (rng.uniform(60.0, 900.0) * if name == "fuzz" { 3.0 } else { 1.0 }) as i64;

        json!({"id": 10_000 + i, "name": name, "head_sha": commit, "event": event,
               "conclusion": if rng.chance(0.08) { "failure" } else { "success" },
               "run_attempt": if rng.chance(0.05) { 2 } else { 1 }, "run_started_at": date, "created_at": date,
               "updated_at": fmt(start + secs), "html_url": format!("https://example.invalid/runs/{}", 10_000 + i)})
    })?;

    // The workspace without its largest crate, built on the same machine as all of it.
    let tl = timeline(20 * scale, 14.0, rng);
    em.emit(("syn-compile-lite", "compile", "Synthetic compile, lite", None), &tl, None, NONE, |_, commit, _| {
        let units: Vec<f64> = ct.iter().map(|v| (v * rng.uniform(0.95, 1.05) * 100.0).round() / 100.0).collect();
        let units = &units[1..];
        let named: Map<String, Value> =
            units.iter().enumerate().map(|(i, v)| (format!("crate-{}", i + 1), json!({"seconds": v}))).collect();

        json!({"commit": commit, "toolchain": "nightly (synthetic)", "run": null, "runner": "github-hosted",
               "profile": "release, lite", "total_seconds": units.iter().sum::<f64>() * 0.7, "units": named})
    })?;

    // components: every kind attributed to one, some of a source to one and the rest to another
    let component = |id: &str, title: &str, typ: &str, patterns: &[(&str, &[&str])]| Component {
        id: id.into(),
        title: title.into(),
        typ: typ.into(),
        description: json!(format!("Synthetic {typ}.")),
        project: json!("syn"),
        patterns: patterns
            .iter()
            .map(|(sid, ps)| (sid.to_string(), ps.iter().map(|p| glob::Pattern::new(p).expect("a pattern")).collect()))
            .collect(),
    };

    let components = [
        component(
            "runtime-a",
            "Runtime A",
            "library",
            &[
                ("syn-bench", &["suite[0-4]/**"]),
                ("syn-fuzz", &["target_[0-3]", "proptest", "proptest/**"]),
                ("syn-wire-a", &["a"]),
                ("syn-size", &["ffi/**"]),
                ("syn-compile", &["crate-[0-3]"]),
                ("syn-coverage", &["unit-[0-2]"]),
            ],
        ),
        component(
            "runtime-b",
            "Runtime B",
            "library",
            &[("syn-bench-ts", &["**"]), ("syn-wire-b", &["b"]), ("syn-wire-b-wasm", &["b"])],
        ),
        component(
            "codegen",
            "Code generator",
            "binary",
            &[
                ("syn-codegen", &["*"]),
                ("syn-fuzz", &["target_[4-6]"]),
                ("syn-size", &["cli/**"]),
                ("syn-compile", &["crate-7"]),
                ("syn-coverage", &["unit-5"]),
                ("syn-ci", &["release"]),
            ],
        ),
    ];

    let side = |source: &str, name: String, metric: &str, keys: Option<String>| json!({"source": source, "name": name, "metric": metric, "keys": keys});
    let suites: Vec<Value> =
        [("syn-bench", "Rust", "instructions"), ("syn-bench-ts", "TypeScript", "instructions-opt")]
            .iter()
            .flat_map(|(s, name, metric)| {
                (0..6).map(move |n| side(s, format!("{name} suite{n}"), metric, Some(format!("suite{n}/bench*/*"))))
            })
            .collect();

    write_manifest(
        out,
        &em.entries,
        &json!({"title": "Synthetic Observatory"}),
        &[
            // Another implementation, in both its metrics.
            json!({"id": "runtime", "kind": "bench", "title": "Runtime", "note": "TypeScript is counted after JIT warm-up.",
                   "against": side("syn-bench", "Rust".into(), "instructions", None),
                   "sources": [side("syn-bench-ts", "TypeScript".into(), "instructions-opt", None),
                               side("syn-bench-ts", "TypeScript no-opt".into(), "instructions", None)]}),
            // Two benchmarks of one source, at three payload sizes.
            json!({"id": "route", "kind": "bench", "title": "Route", "note": null,
                   "against": side("syn-bench", "Direct".into(), "instructions", Some("suite0/bench1/**".into())),
                   "sources": [side("syn-bench", "Wrapped".into(), "instructions", Some("suite0/bench0/**".into()))]}),
            // Twelve sides: six suites, in both sources.
            json!({"id": "suites", "kind": "bench", "title": "Suites", "note": null, "against": suites[0], "sources": suites[1..]}),
            // The same benchmarks on another architecture.
            json!({"id": "arm", "kind": "bench", "title": "ARM", "note": null,
                   "against": side("syn-bench-ts", "x86_64".into(), "instructions", None),
                   "sources": [side("syn-bench-ts", "aarch64".into(), "instructions@aarch64-linux", None)]}),
            // The same artifacts, built for three targets.
            json!({"id": "size-targets", "kind": "size", "title": "Size per target", "note": null,
                   "against": side("syn-size", "x86_64".into(), "bytes@x86_64-linux", None),
                   "sources": [side("syn-size", "aarch64".into(), "bytes@aarch64-linux", None),
                               side("syn-size", "wasm32".into(), "bytes@wasm32", None)]}),
            // One workspace, built two ways.
            json!({"id": "features", "kind": "compile", "title": "Features", "note": null,
                   "against": side("syn-compile", "All of it".into(), "seconds@github-hosted", None),
                   "sources": [side("syn-compile-lite", "Without crate-0".into(), "seconds@github-hosted", None)]}),
        ],
        &json!([{"id": "syn", "title": "Synthetic protocol", "description": "A protocol, its runtimes and its generator.",
                 "repo": "syn"}]),
        &json!([{"id": "wire", "description": "Wire features × runtimes.", "project": "syn"},
                {"id": "codegen", "description": "Generator features × target languages.", "project": "syn"}]),
        &components,
    )
}
