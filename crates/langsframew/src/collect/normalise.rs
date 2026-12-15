//! Each kind's report, normalised to rows (DATA.md, per kind).

use super::{Key, Norm, Row, Version};
use chrono::DateTime;
use serde_json::{Map, Value, json};
use std::collections::HashSet;

pub const STATES: [&str; 4] = ["supported", "partial", "ignored", "unsupported"];
pub const VERDICTS: [&str; 6] = ["proven", "unproven", "regressed", "partial", "ignored", "unsupported"];
const FUZZ_METRICS: [(&str, &str); 4] =
    [("executions", "executions"), ("corpus", "inputs"), ("findings", "findings"), ("seconds", "s")];
const COVERAGE_METRICS: [&str; 3] = ["lines", "functions", "branches"];

type Result<T> = std::result::Result<T, String>;

fn key(a: impl Into<String>, b: impl Into<String>) -> Key {
    (a.into(), b.into())
}

impl Norm {
    fn row(&mut self, k: Key, value: Value, unit: Option<&str>, typ: &'static str) {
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
                // format 2: {value, runner, spread?}
                Some(v) => {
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
    norm.shard = without(rep, &["commit", "toolchain", "date", "run"]);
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
    let mut norm = Norm::default();
    let mut subjects: Vec<(String, Option<&Value>)> = Vec::new();
    if let Some(Value::Array(list)) = rep.get("subjects") {
        for x in list {
            let x = object(x)?;
            subjects.push((claims_column(x.get("name"), x.get("axes"))?, x.get("claims")));
        }
        norm = norm.envelope(rep);
    } else if let Some(Value::Array(list)) = rep.get("generators") {
        for g in list {
            let name = g.get("name").and_then(Value::as_str).ok_or("a generator needs a `name`")?;
            subjects.push((name.to_string(), g.get("support")));
        }
    } else if let Some(support @ Value::Object(_)) = rep.get("support") {
        let name = rep.get("runtime").and_then(Value::as_str).filter(|r| !r.is_empty()).unwrap_or("runtime");
        subjects.push((name.to_string(), Some(support)));
    } else {
        return Err("none of `subjects`, `generators` or `support`".into());
    }
    let mut shard = Map::new();
    for (subject, support) in subjects {
        let mut sh = Map::new();
        for (feat, s) in entries(support, "support")? {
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
            sh.insert(
                feat.clone(),
                json!({"state": state, "level": level,
                       "proven_by": sorted_list(s.get("proven_by"))?, "failing": sorted_list(s.get("failing"))?,
                       "note": get("note"), "tracking": get("tracking")}),
            );
        }
        shard.insert(subject, Value::Object(sh));
    }
    norm.shard = json!({ "subjects": shard });
    Ok(norm)
}

/// A `verdict` row beside every `state` row (DATA.md "Verdicts"). `versions`
/// are in order, since a verdict depends on the ones before it. An
/// acknowledged entry in `ledger` forgets that its claim was proven.
pub fn add_verdicts(versions: &mut [Version], features: &Map<String, Value>, ledger: Option<&[Map<String, Value>]>) {
    let mut acks: HashSet<(String, usize)> = HashSet::new();
    for e in ledger.unwrap_or(&[]) {
        let get = |k: &str| e.get(k).cloned().unwrap_or(Value::Null);
        if let (Some(s), Some(f), Some(v)) = (get("subject").as_str(), get("feature").as_str(), get("version").as_u64())
        {
            acks.insert((format!("{s}/{f}"), v as usize));
        }
    }
    let mut proven: HashSet<String> = HashSet::new();
    let none = Value::Null;
    for (vi, v) in versions.iter_mut().enumerate() {
        let rows = &mut v.norm.rows;
        let claims: Vec<String> = rows.keys().filter(|(_, m)| m == "state").map(|(k, _)| k.clone()).collect();
        for k in claims {
            if acks.contains(&(k.clone(), vi)) {
                proven.remove(&k);
            }
            let f = features.get(k.split_once('/').map_or("", |(_, f)| f)).unwrap_or(&none);
            let levels: Vec<&str> = f["levels"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let at = |l: &str| levels.iter().position(|x| *x == l);
            let mut level = rows.get(&key(&k, "level")).and_then(|r| r.value.as_str()).map(str::to_string);
            // A level off the feature's ladder counts as none.
            if level.as_deref().is_some_and(|l| !levels.is_empty() && at(l).is_none()) {
                rows.insert(key(&k, "level"), Row { value: Value::Null, unit: None, typ: "state" });
                level = None;
            }
            let state = rows[&key(&k, "state")].value.as_str().map(str::to_string);
            let mut verdict = match (state.as_deref(), f["requires"].as_str()) {
                (Some("supported"), Some(req)) if level.as_deref().and_then(at) >= at(req) => Some("proven".into()),
                (Some("supported"), Some(_)) => Some("unproven".into()),
                (Some("supported"), None) => Some("proven".into()),
                (s, _) => s.map(str::to_string),
            };
            if verdict.as_deref() == Some("proven") {
                proven.insert(k.clone());
            } else if verdict.is_some() && proven.contains(&k) {
                verdict = Some("regressed".into());
            }
            rows.insert(key(&k, "verdict"), Row { value: json!(verdict), unit: None, typ: "state" });
        }
    }
}

pub fn size(rep: &Value) -> Result<Norm> {
    let rep = object(rep)?;
    let arts = rep.get("artifacts").and_then(Value::as_object).ok_or("no `artifacts` object")?;
    let mut norm = Norm::default();
    let mut shard = Map::new();
    for (aid, a) in arts {
        let a = a.as_object().ok_or(format!("artifact {aid} is not an object"))?;
        let (b, g) = (num(a.get("bytes")), num(a.get("gzip_bytes")));
        shard.insert(aid.clone(), json!({"bytes": b, "gzip_bytes": g}));
        norm.row(key(aid, "bytes"), b, Some("bytes"), "number");
        if a.contains_key("gzip_bytes") {
            norm.row(key(aid, "gzip_bytes"), g, Some("bytes"), "number");
        }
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
    norm.shard = without(rep, &["format", "commit", "toolchain", "run"]);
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
    fn conformance_generators_shape() {
        let n = conformance(&json!({
            "features": [{"id": "f"}],
            "generators": [
                {"name": "rust", "support": {"f": {"state": "supported", "proven_by": ["b", "a"], "since": "1"}}},
                {"name": "ts", "support": {"f": {"state": "bogus"}}}]}))
        .unwrap();
        assert_eq!(vals(&n), map(&[(("rust/f", "state"), json!("supported")), (("ts/f", "state"), Value::Null)]));
        let rust = &n.shard["subjects"]["rust"]["f"];
        assert_eq!(rust["proven_by"], json!(["a", "b"]));
        assert!(rust.get("since").is_none());
        assert_eq!(n.shard["subjects"]["ts"]["f"]["state"], Value::Null);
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
    fn conformance_rejects_other_shapes() {
        assert!(conformance(&json!({"hello": 1})).is_err());
    }

    #[test]
    fn coverage_percentages() {
        let n = coverage(
            &json!({"totals": {"lines": {"covered": 1, "total": 3}, "functions": {"covered": 0, "total": 0}}}),
        )
        .unwrap();
        assert_eq!(vals(&n), map(&[(("total", "lines"), json!(33.33)), (("total", "functions"), Value::Null)]));
    }

    #[test]
    fn acknowledged() {
        let run = |ledger: Option<Vec<Map<String, Value>>>| {
            let mut vs: Vec<Version> = ["supported", "partial", "supported", "partial"]
                .iter()
                .enumerate()
                .map(|(i, st)| {
                    let mut norm = Norm::default();
                    norm.row(key("s/f", "state"), json!(st), None, "state");
                    Version::new(i.to_string(), i.to_string(), "d".into(), "c".into(), norm)
                })
                .collect();
            add_verdicts(&mut vs, &Map::new(), ledger.as_deref());
            json!(vs.iter().map(|v| v.norm.rows[&key("s/f", "verdict")].value.clone()).collect::<Vec<_>>())
        };
        let ack = |vi: Value| json!({"subject": "s", "feature": "f", "version": vi}).as_object().unwrap().clone();
        assert_eq!(run(None), json!(["proven", "regressed", "proven", "regressed"]));
        // Forgotten from its version on; a later drop regresses again.
        assert_eq!(run(Some(vec![ack(json!(1))])), json!(["proven", "partial", "proven", "regressed"]));
        assert_eq!(run(Some(vec![ack(Value::Null)])), json!(["proven", "regressed", "proven", "regressed"]));
    }
}
