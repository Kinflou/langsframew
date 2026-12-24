//! Each kind's report, normalised to rows (DATA.md, per kind).

//
use super::{Key, Norm, Row, key};
use crate::Result;

//
use chrono::DateTime;
use serde_json::{Map, Value, json};

pub const STATES: [&str; 4] = ["supported", "partial", "ignored", "unsupported"];
const FUZZ_METRICS: [(&str, &str); 4] =
    [("executions", "executions"), ("corpus", "inputs"), ("findings", "findings"), ("seconds", "s")];
const COVERAGE_METRICS: [&str; 3] = ["lines", "functions", "branches"];

impl Norm {
    pub(crate) fn row(&mut self, k: Key, value: Value, unit: Option<&str>, typ: &'static str) {
        self.rows.insert(k, Row { value, unit: unit.map(str::to_string), typ });
    }

    /// The report's `commit`, `toolchain` and `run`.
    fn envelope(mut self, rep: &Map<String, Value>) -> Self {
        let s = |k: &str| rep.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        (self.commit, self.toolchain, self.run) = (s("commit"), s("toolchain"), s("run"));

        self
    }
}

/// A number as it is, else null.
fn num(v: Option<&Value>) -> Value {
    v.filter(|x| x.is_number()).cloned().unwrap_or(Value::Null)
}

fn object(v: &Value) -> Result<&Map<String, Value>> {
    v.as_object().ok_or_else(|| "not an object".to_string())
}

/// An optional object's entries: none when absent or null.
fn entries<'a>(v: Option<&'a Value>, what: &str) -> Result<impl Iterator<Item = (&'a String, &'a Value)>> {
    match v {
        None | Some(Value::Null) => Ok(None.into_iter().flatten()),
        Some(Value::Object(m)) => Ok(Some(m.iter()).into_iter().flatten()),
        Some(_) => Err(format!("`{what}` is not an object")),
    }
}

/// A value as text in a key: strings as they are, anything else as JSON.
fn text(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_string)
}

/// `name`, or `name@runner` when a runner is given.
fn at_runner(name: &str, runner: Option<&Value>) -> String {
    match runner {
        None | Some(Value::Null) => name.to_string(),
        Some(Value::String(s)) if s.is_empty() => name.to_string(),
        Some(r) => format!("{name}@{}", text(r)),
    }
}

/// What is reported per target (DATA.md "Targets"): each target's entry of `entry`'s `targets`.
fn targets<'a>(entry: &'a Map<String, Value>, what: &str) -> Result<Vec<(&'a String, &'a Map<String, Value>)>> {
    let by_target = match entry.get("targets") {
        None | Some(Value::Null) => return Ok(vec![]),
        Some(Value::Object(m)) => m,
        Some(_) => return Err(format!("{what}: `targets` is an object")),
    };

    by_target
        .iter()
        .map(|(target, v)| {
            if target.is_empty() || target.contains(['/', '@']) {
                return Err(format!("{what}: a target's name has no `/` or `@` and isn't empty: {target:?}"));
            }

            Ok((target, v.as_object().ok_or(format!("{what}: target {target} is not an object"))?))
        })
        .collect()
}

fn without(rep: &Map<String, Value>, drop: &[&str]) -> Value {
    Value::Object(
        rep.iter().filter(|(k, _)| !drop.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect(),
    )
}

pub fn bench(rep: &Value) -> Result<Norm> {
    let rep = object(rep)?;
    let benches_in = rep.get("benches").and_then(Value::as_object).ok_or("no `benches` object")?;
    let mut norm = Norm::default();
    let mut benches = Map::new();

    for (bid, entry) in benches_in {
        let entry = entry.as_object().ok_or(format!("bench {bid} is not an object"))?;
        let mut out = Map::new();
        for (name, v) in entry {
            let (metric, value, unit) = match v.as_object() {
                // format 2: {value, runner, spread?}, or {targets: {<target>: {value, spread?}}}, or both
                Some(v) => {
                    let what = format!("bench {bid}: {name}");
                    let by_target = targets(v, &what)?;
                    if !by_target.is_empty() && !matches!(v.get("runner"), None | Some(Value::Null)) {
                        return Err(format!("{what} has a `runner` or `targets`, not both"));
                    }

                    for (target, t) in &by_target {
                        let metric = format!("{name}@{target}");
                        if let Some(s) = t.get("spread").filter(|s| s.is_number()) {
                            norm.spread.insert(key(bid, &metric), s.clone());
                        }

                        let value = num(t.get("value"));
                        out.insert(metric.clone(), value.clone());
                        norm.targets.insert(key(bid, &metric), target.to_string());
                        norm.row(key(bid, metric), value, Some(name), "number");
                    }

                    if !by_target.is_empty() && !v.contains_key("value") {
                        continue;
                    }

                    let metric = at_runner(name, v.get("runner"));
                    if let Some(s) = v.get("spread").filter(|s| s.is_number()) {
                        norm.spread.insert(key(bid, &metric), s.clone());
                    }

                    (metric, num(v.get("value")), name.clone())
                }
                // format 1: {"ir": N}
                None => {
                    let metric = if name == "ir" { "instructions".to_string() } else { name.clone() };

                    (metric.clone(), num(Some(v)), metric)
                }
            };
            out.insert(metric.clone(), value.clone());
            norm.row(key(bid, metric), value, Some(&unit), "number");
        }

        benches.insert(bid.clone(), Value::Object(out));
    }

    norm.shard = json!({ "benches": benches });

    Ok(norm.envelope(rep))
}

pub fn fuzz(rep: &Value) -> Result<Norm> {
    let rep = object(rep)?;
    let mut norm = Norm::default();

    for (target, t) in entries(rep.get("targets"), "targets")? {
        let broken = t.as_object().is_none_or(|t| t.contains_key("error"));
        for (metric, unit) in FUZZ_METRICS {
            let v = if broken { Value::Null } else { num(t.get(metric)) };
            norm.row(key(target, metric), v, Some(unit), "number");
        }
    }

    if let Some(pt) = rep.get("proptest").and_then(Value::as_object) {
        for (prop, verdict) in entries(pt.get("properties"), "properties")? {
            let v = verdict.as_str().filter(|s| matches!(*s, "pass" | "fail")).map_or(Value::Null, Value::from);
            norm.row(key(format!("proptest/{prop}"), "verdict"), v, None, "verdict");
        }
        norm.row(key("proptest", "cases"), num(pt.get("cases")), Some("cases"), "number");
    }

    norm.shard = without(rep, &["commit", "toolchain", "date", "run", "sources"]);

    Ok(norm.envelope(rep))
}

/// A claims report subject's column: its name, then its axes in key order
/// (`clox[target=x86_64-unknown-linux-gnu]`).
pub fn claims_column(name: Option<&Value>, axes: Option<&Value>) -> Result<String> {
    let name = name.and_then(Value::as_str).filter(|n| !n.is_empty()).ok_or("a subject needs a `name`")?;
    let col = match axes {
        None | Some(Value::Null) => name.to_string(),
        Some(Value::Object(m)) if m.is_empty() => name.to_string(),
        // serde_json's maps are sorted
        Some(Value::Object(m)) => {
            format!("{name}[{}]", m.iter().map(|(k, v)| format!("{k}={}", text(v))).collect::<Vec<_>>().join(","))
        }
        Some(_) => return Err(format!("subject {name}: `axes` is an object")),
    };

    if col.contains('/') {
        return Err(format!("subject {col}: no `/` in a name or an axis"));
    }

    Ok(col)
}

/// A list of strings, sorted; null when absent.
fn sorted_list(v: Option<&Value>) -> Result<Value> {
    match v {
        None | Some(Value::Null) => Ok(Value::Null),
        Some(Value::Array(a)) => {
            let mut s: Vec<&str> =
                a.iter().map(|x| x.as_str().ok_or_else(|| "a list of strings".to_string())).collect::<Result<_>>()?;
            s.sort_unstable();

            Ok(json!(s))
        }
        Some(_) => Err("a list of strings".into()),
    }
}

pub fn conformance(rep: &Value) -> Result<Norm> {
    let rep = object(rep)?;
    let list = rep.get("subjects").and_then(Value::as_array).ok_or("no `subjects` list")?;
    let named = |v: Option<&Value>, what: &str| match v {
        None => Ok(None),
        Some(Value::String(v)) if !v.is_empty() => Ok(Some(v.clone())),
        Some(_) => Err(what.to_string()),
    };

    let against = named(rep.get("against"), "`against` is a version")?;

    // Each subject's `against` (its axis, else the report's) and `role`.
    let (mut checked, mut roles, mut measured) = (Map::new(), Map::new(), Map::new());
    let mut subjects: Vec<(String, Option<&Value>)> = Vec::new();

    for x in list {
        let x = object(x)?;
        let col = claims_column(x.get("name"), x.get("axes"))?;
        let axis = named(x.get("axes").and_then(|a| a.get("against")), "an `against` axis is a version")?;
        if let Some(v) = axis.or(against.clone()) {
            checked.insert(col.clone(), json!(v));
        }
        if let Some(r) = named(x.get("role"), "a subject's `role` is a role's id")? {
            roles.insert(col.clone(), json!(r));
        }
        if let Some(c) = named(x.get("commit"), "a subject's `commit` is a commit")? {
            measured.insert(col.clone(), json!(c));
        }

        subjects.push((col, x.get("claims")));
    }

    let mut norm = Norm::default().envelope(rep);
    measured.retain(|_, c| c.as_str() != norm.commit.as_deref());
    norm.measured = measured;
    let mut shard = Map::new();

    for (subject, claims) in subjects {
        let mut sh = Map::new();
        for (feat, s) in entries(claims, "claims")? {
            let k = format!("{subject}/{feat}");
            let empty = Map::new();
            let s = s.as_object().unwrap_or(&empty);
            let state =
                s.get("state").and_then(Value::as_str).filter(|x| STATES.contains(x)).map_or(Value::Null, Value::from);
            norm.row(key(&k, "state"), state.clone(), None, "state");
            let level =
                s.get("level").and_then(Value::as_str).filter(|l| !l.is_empty()).map_or(Value::Null, Value::from);
            if s.contains_key("level") {
                norm.row(key(&k, "level"), level.clone(), None, "state");
            }
            let get = |f: &str| s.get(f).cloned().unwrap_or(Value::Null);
            let list = |f: &str| sorted_list(s.get(f));
            sh.insert(
                feat.clone(),
                json!({"state": state, "level": level, "reported_level": level, "lowered": null,
                       "proven_by": list("proven_by")?, "failing": list("failing")?,
                       "fuzzed_by": list("fuzzed_by")?, "benched_by": list("benched_by")?,
                       "note": get("note"), "tracking": get("tracking"), "flags": null,
                       "absent": null}),
            );
        }

        shard.insert(subject, Value::Object(sh));
    }

    norm.shard = json!({ "subjects": shard, "against": checked, "roles": roles, "evidence": {"fuzz": null} });

    Ok(norm)
}

pub fn size(rep: &Value) -> Result<Norm> {
    let rep = object(rep)?;
    let arts = rep.get("artifacts").and_then(Value::as_object).ok_or("no `artifacts` object")?;
    let mut norm = Norm::default();
    let mut shard = Map::new();

    for (aid, a) in arts {
        let a = a.as_object().ok_or(format!("artifact {aid} is not an object"))?;
        let by_target = targets(a, &format!("artifact {aid}"))?;
        let mut out = Map::new();

        // The artifact's own numbers, when it has them, then each target's.
        let own = (by_target.is_empty() || a.contains_key("bytes")).then_some((None, a));
        for (target, a) in own.into_iter().chain(by_target.into_iter().map(|(t, a)| (Some(t), a))) {
            let mut sizes = Map::new();

            for name in ["bytes", "gzip_bytes"] {
                let value = num(a.get(name));
                sizes.insert(name.into(), value.clone());

                if name == "bytes" || a.contains_key(name) {
                    let metric = target.map_or(name.to_string(), |t| format!("{name}@{t}"));
                    if let Some(t) = target {
                        norm.targets.insert(key(aid, &metric), t.clone());
                    }

                    norm.row(key(aid, metric), value, Some("bytes"), "number");
                }
            }

            match target {
                None => out.append(&mut sizes),
                Some(t) => {
                    let all = out.entry("targets").or_insert_with(|| json!({}));
                    all[t.as_str()] = sizes.into();
                }
            }
        }

        shard.insert(aid.clone(), out.into());
    }

    norm.shard = json!({ "artifacts": shard });

    Ok(norm.envelope(rep))
}

pub fn compile(rep: &Value) -> Result<Norm> {
    let rep = object(rep)?;
    let units = rep.get("units").and_then(Value::as_object).ok_or("no `units` object")?;
    let metric = at_runner("seconds", rep.get("runner"));
    let mut norm = Norm::default();

    for (krate, u) in units {
        norm.row(key(krate, &metric), num(u.get("seconds")), Some("s"), "number");
    }

    norm.row(key("total", &metric), num(rep.get("total_seconds")), Some("s"), "number");
    norm.shard = without(rep, &["format", "commit", "toolchain", "run", "sources"]);

    Ok(norm.envelope(rep))
}

fn counts(c: &Value) -> Result<Map<String, Value>> {
    let c = c.as_object().ok_or("coverage entry is not an object")?;
    let out: Map<String, Value> = COVERAGE_METRICS
        .iter()
        .filter_map(|m| {
            let v = c.get(*m)?.as_object()?;

            Some((m.to_string(), json!({"covered": num(v.get("covered")), "total": num(v.get("total"))})))
        })
        .collect();
    if out.is_empty() {
        return Err("coverage entry has no counts".into());
    }

    Ok(out)
}

pub fn coverage(rep: &Value) -> Result<Norm> {
    let rep = object(rep)?;
    let totals = counts(rep.get("totals").filter(|t| t.is_object()).ok_or("no `totals` object")?)?;
    let mut units = Map::new();

    for (u, c) in entries(rep.get("units"), "units")? {
        units.insert(u.clone(), Value::Object(counts(c)?));
    }

    let mut norm = Norm::default();
    let all = std::iter::once(("total", &totals))
        .chain(units.iter().map(|(u, c)| (u.as_str(), c.as_object().expect("counts"))));

    for (k, c) in all {
        for (m, v) in c {
            let pct = match (v["covered"].as_f64(), v["total"].as_f64()) {
                (Some(c), Some(t)) if t != 0.0 => json!((c / t * 10000.0).round() / 100.0),
                _ => Value::Null,
            };
            norm.row(key(k, m), pct, Some("%"), "number");
        }
    }

    norm.shard = json!({"totals": totals, "units": units});

    Ok(norm.envelope(rep))
}

pub fn normaliser(kind: &str) -> fn(&Value) -> Result<Norm> {
    match kind {
        "bench" => bench,
        "fuzz" => fuzz,
        "conformance" => conformance,
        "size" => size,
        "compile" => compile,
        "coverage" => coverage,
        _ => panic!("no normaliser for {kind}"),
    }
}

/// One workflow run (GitHub API shape) as a Norm.
pub fn run(r: &Value) -> Norm {
    let name = r["name"].as_str().filter(|s| !s.is_empty()).unwrap_or("workflow");
    let started = r["run_started_at"].as_str().filter(|s| !s.is_empty()).or(r["created_at"].as_str());
    let ts = |s: Option<&str>| DateTime::parse_from_rfc3339(s?).ok();
    let dur = ts(started).zip(ts(r["updated_at"].as_str())).map(|(s, u)| (u - s).num_seconds().max(0));
    let verdict = match r["conclusion"].as_str() {
        Some("success") => Some("pass"),
        Some("failure" | "timed_out") => Some("fail"),
        _ => None,
    };

    let mut norm = Norm::default();
    norm.row(key(name, "duration_s"), json!(dur), Some("s"), "number");
    norm.row(key(name, "attempts"), r["run_attempt"].clone(), None, "number");
    norm.row(key(name, "conclusion"), json!(verdict), None, "verdict");
    norm.shard = json!({"workflow": name, "event": r["event"], "conclusion": r["conclusion"],
                        "run_attempt": r["run_attempt"], "duration_s": dur, "html_url": r["html_url"]});
    norm.commit = r["head_sha"].as_str().map(str::to_string);
    norm.run = r["html_url"].as_str().map(str::to_string);

    norm
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn vals(n: &Norm) -> HashMap<Key, Value> {
        n.rows.iter().map(|(k, r)| (k.clone(), r.value.clone())).collect()
    }

    fn map(items: &[((&str, &str), Value)]) -> HashMap<Key, Value> {
        items.iter().map(|((a, b), v)| (key(*a, *b), v.clone())).collect()
    }

    #[test]
    fn bench_format2() {
        let n = bench(&json!({"benches": {"x": {"wall": {"value": 5, "runner": "ci-a", "spread": 1}}}})).unwrap();
        assert_eq!(vals(&n), map(&[(("x", "wall@ci-a"), json!(5))]));
        assert_eq!(n.rows[&key("x", "wall@ci-a")].unit.as_deref(), Some("wall"));
        assert_eq!(n.shard, json!({"benches": {"x": {"wall@ci-a": 5}}}));
        assert_eq!(n.spread, HashMap::from([(key("x", "wall@ci-a"), json!(1))]));
    }

    #[test]
    fn bench_format2_without_runner() {
        let n = bench(&json!({"benches": {"x": {
            "instructions": {"value": 9, "spread": 0}, "instructions-opt": {"value": 3, "runner": null}}}}))
        .unwrap();
        assert_eq!(vals(&n), map(&[(("x", "instructions"), json!(9)), (("x", "instructions-opt"), json!(3))]));
        assert_eq!(n.rows[&key("x", "instructions-opt")].unit.as_deref(), Some("instructions-opt"));
    }

    #[test]
    fn bench_format1() {
        let n = bench(&json!({"commit": "ab", "benches": {"x": {"ir": 7}}})).unwrap();
        assert_eq!(vals(&n), map(&[(("x", "instructions"), json!(7))]));
        assert_eq!(n.commit.as_deref(), Some("ab"));
    }

    #[test]
    fn numbers_per_target() {
        let n = bench(&json!({"benches": {"a": {
            "instructions": {"value": 5, "targets": {"arm": {"value": 7, "spread": 0.1}, "wasm32": {"value": 9}}},
            "code_bytes": {"targets": {"arm": {"value": 3}}}}}}))
        .unwrap();
        assert_eq!(
            vals(&n),
            map(&[
                (("a", "instructions"), json!(5)),
                (("a", "instructions@arm"), json!(7)),
                (("a", "instructions@wasm32"), json!(9)),
                (("a", "code_bytes@arm"), json!(3)),
            ])
        );
        assert_eq!(n.rows[&key("a", "instructions@arm")].unit.as_deref(), Some("instructions"));
        assert_eq!(n.targets[&key("a", "instructions@arm")], "arm");
        assert!(!n.targets.contains_key(&key("a", "instructions")));
        assert_eq!(n.spread[&key("a", "instructions@arm")], json!(0.1));

        let n = size(&json!({"artifacts": {
            "cli": {"targets": {"arm": {"bytes": 10, "gzip_bytes": 4}, "wasm32": {"bytes": 8}}},
            "lib": {"bytes": 1, "targets": {"arm": {"bytes": 2}}}}}))
        .unwrap();
        assert_eq!(
            vals(&n),
            map(&[
                (("cli", "bytes@arm"), json!(10)),
                (("cli", "gzip_bytes@arm"), json!(4)),
                (("cli", "bytes@wasm32"), json!(8)),
                (("lib", "bytes"), json!(1)),
                (("lib", "bytes@arm"), json!(2)),
            ])
        );
        assert_eq!(n.shard["artifacts"]["cli"]["targets"]["arm"], json!({"bytes": 10, "gzip_bytes": 4}));
        assert!(n.shard["artifacts"]["cli"].get("bytes").is_none());

        for bad in [json!({"a/b": {"bytes": 1}}), json!({"a@b": {"bytes": 1}}), json!({"": {"bytes": 1}}), json!([1])] {
            assert!(size(&json!({"artifacts": {"x": {"targets": bad}}})).is_err());
        }
        let both = json!({"value": 1, "runner": "x", "targets": {"arm": {"value": 1}}});
        assert!(bench(&json!({"benches": {"a": {"ns": both}}})).is_err());
    }

    #[test]
    fn fuzz_error_target_is_all_nulls() {
        let n = fuzz(&json!({"targets": {"t": {"error": "x", "executions": 5}}})).unwrap();
        assert_eq!(vals(&n), FUZZ_METRICS.iter().map(|(m, _)| (key("t", *m), Value::Null)).collect());
    }

    #[test]
    fn proptest_verdicts() {
        let n =
            fuzz(&json!({"proptest": {"cases": 9, "properties": {"a": "pass", "b": "fail", "c": "weird"}}})).unwrap();
        let want = [
            (("proptest/a", "verdict"), json!("pass")),
            (("proptest/b", "verdict"), json!("fail")),
            (("proptest/c", "verdict"), Value::Null),
            (("proptest", "cases"), json!(9)),
        ];
        assert_eq!(vals(&n), map(&want));
    }

    #[test]
    fn claims_columns() {
        assert_eq!(claims_column(Some(&json!("clox")), Some(&json!({"b": "2", "a": "1"}))).unwrap(), "clox[a=1,b=2]");
        assert_eq!(claims_column(Some(&json!("clox")), None).unwrap(), "clox");
        for (name, axes) in [
            (json!(""), Value::Null),
            (json!("a/b"), Value::Null),
            (json!("x"), json!({"t": "a/b"})),
            (json!("x"), json!([1])),
        ] {
            assert!(claims_column(Some(&name), Some(&axes)).is_err(), "{name} {axes}");
        }
    }

    #[test]
    fn conformance_claims() {
        let n = conformance(&json!({"commit": "c", "subjects": [
            {"name": "rust", "claims": {"f": {"state": "supported", "proven_by": ["b", "a"]}}},
            {"name": "ts", "claims": {"f": {"state": "bogus"}}}]}))
        .unwrap();
        assert_eq!(vals(&n), map(&[(("rust/f", "state"), json!("supported")), (("ts/f", "state"), Value::Null)]));
        assert_eq!(n.shard["subjects"]["rust"]["f"]["proven_by"], json!(["a", "b"]));
        assert_eq!(n.commit.as_deref(), Some("c"));
    }

    #[test]
    fn conformance_rejects_other_shapes() {
        for rep in [
            json!({"hello": 1}),
            json!({"features": [], "generators": [{"name": "rust", "support": {}}]}),
            json!({"runtime": "rust", "support": {}}),
        ] {
            assert!(conformance(&rep).is_err(), "{rep}");
        }
    }

    #[test]
    fn coverage_percentages() {
        let n = coverage(
            &json!({"totals": {"lines": {"covered": 1, "total": 3}, "functions": {"covered": 0, "total": 0}}}),
        )
        .unwrap();
        assert_eq!(vals(&n), map(&[(("total", "lines"), json!(33.33)), (("total", "functions"), Value::Null)]));
    }
}
