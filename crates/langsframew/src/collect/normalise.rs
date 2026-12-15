//! Each kind's report, normalised to rows (DATA.md, per kind).

use super::{Key, Norm, Row, Version};
use crate::py::{self, Num, obj, str_or_none, truthy};
use chrono::DateTime;
use serde_json::{Map, Value};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

pub const STATES: [&str; 4] = ["supported", "partial", "ignored", "unsupported"];
pub const VERDICTS: [&str; 6] = ["proven", "unproven", "regressed", "partial", "ignored", "unsupported"];
const FUZZ_METRICS: [(&str, &str); 4] =
    [("executions", "executions"), ("corpus", "inputs"), ("findings", "findings"), ("seconds", "s")];
const COVERAGE_METRICS: [&str; 3] = ["lines", "functions", "branches"];

type Result<T> = std::result::Result<T, String>;

fn key(a: impl Into<String>, b: impl Into<String>) -> Key {
    (a.into(), b.into())
}

fn row(value: Value, unit: Option<&str>, typ: &'static str) -> Row {
    Row { value, unit: unit.map(str::to_string), typ }
}

/// `_num`: the number as it is, else null.
fn num(v: Option<&Value>) -> Value {
    match v {
        Some(x @ Value::Number(_)) => x.clone(),
        _ => Value::Null,
    }
}

fn obj_of(v: &Value) -> Result<&Map<String, Value>> {
    v.as_object().ok_or_else(|| "not an object".to_string())
}

/// `(x or {}).items()`: an object's entries, none for a falsy value.
fn items_or_empty<'a>(v: Option<&'a Value>, what: &str) -> Result<Vec<(&'a String, &'a Value)>> {
    match v {
        Some(x) if truthy(x) => match x.as_object() {
            Some(m) => Ok(m.iter().collect()),
            None => Err(format!("`{what}` has no attribute 'items'")),
        },
        _ => Ok(Vec::new()),
    }
}

/// The report's `commit`, `toolchain` and `run`, each a non-empty string or none.
fn envelope(rep: &Map<String, Value>) -> (Option<String>, Option<String>, Value) {
    (str_or_none(rep.get("commit")), str_or_none(rep.get("toolchain")), py::opt(&str_or_none(rep.get("run"))))
}

fn without(rep: &Map<String, Value>, drop: &[&str]) -> Value {
    Value::Object(
        rep.iter().filter(|(k, _)| !drop.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect(),
    )
}

pub fn bench(rep: &Value) -> Result<Norm> {
    let benches_in = rep.as_object().and_then(|m| m.get("benches")).and_then(Value::as_object);
    let Some(benches_in) = benches_in else { return Err("no `benches` object".into()) };
    let mut norm = Norm::default();
    let mut benches = Map::new();
    for (bid, entry) in benches_in {
        let Some(entry) = entry.as_object() else { return Err(format!("bench {bid} is not an object")) };
        let mut out = Map::new();
        for (name, v) in entry {
            let (metric, value, unit) = if let Some(v) = v.as_object() {
                // format 2: {value, runner, spread?}
                let metric = match v.get("runner") {
                    None | Some(Value::Null) => name.clone(),
                    Some(Value::String(s)) if s.is_empty() => name.clone(),
                    Some(r) => format!("{name}@{}", py::py_str(r)),
                };
                let s = num(v.get("spread"));
                if !s.is_null() {
                    norm.spread.insert(key(bid, &metric), s);
                }
                (metric, num(v.get("value")), name.clone())
            } else {
                // format 1: {"ir": N}
                let metric = if name == "ir" { "instructions".to_string() } else { name.clone() };
                (metric.clone(), num(Some(v)), metric)
            };
            out.insert(metric.clone(), value.clone());
            norm.rows.insert(key(bid, &metric), row(value, Some(&unit), "number"));
        }
        benches.insert(bid.clone(), Value::Object(out));
    }
    let rep = rep.as_object().expect("checked above");
    norm.shard = obj([("benches", Value::Object(benches))]);
    (norm.commit, norm.toolchain, norm.run) = envelope(rep);
    Ok(norm)
}

pub fn fuzz(rep: &Value) -> Result<Norm> {
    let rep = obj_of(rep)?;
    let mut norm = Norm::default();
    for (target, t) in items_or_empty(rep.get("targets"), "targets")? {
        let broken = t.as_object().is_none_or(|t| t.contains_key("error"));
        for (metric, unit) in FUZZ_METRICS {
            let v = if broken { Value::Null } else { num(t.get(metric)) };
            norm.rows.insert(key(target, metric), row(v, Some(unit), "number"));
        }
    }
    if let Some(pt) = rep.get("proptest").and_then(Value::as_object) {
        for (prop, verdict) in items_or_empty(pt.get("properties"), "properties")? {
            let v = match verdict.as_str() {
                Some(s @ ("pass" | "fail")) => Value::from(s),
                _ => Value::Null,
            };
            norm.rows.insert(key(format!("proptest/{prop}"), "verdict"), row(v, None, "verdict"));
        }
        norm.rows.insert(key("proptest", "cases"), row(num(pt.get("cases")), Some("cases"), "number"));
    }
    norm.shard = without(rep, &["commit", "toolchain", "date", "run"]);
    (norm.commit, norm.toolchain, norm.run) = envelope(rep);
    Ok(norm)
}

/// A claims report subject's column: its name, then its axes in key order
/// (`clox[target=x86_64-unknown-linux-gnu]`).
pub fn claims_column(name: Option<&Value>, axes: Option<&Value>) -> Result<String> {
    let Some(Value::String(name)) = name.filter(|n| truthy(n)) else {
        return Err("a subject needs a `name`".into());
    };
    let axes = match axes {
        None | Some(Value::Null) => None,
        Some(Value::Object(m)) => Some(m),
        Some(_) => return Err(format!("subject {name}: `axes` is an object")),
    };
    let mut col = name.clone();
    if let Some(axes) = axes.filter(|m| !m.is_empty()) {
        let mut keys: Vec<&String> = axes.keys().collect();
        keys.sort();
        let parts: Vec<String> = keys.iter().map(|k| format!("{k}={}", py::py_str(&axes[k.as_str()]))).collect();
        col = format!("{col}[{}]", parts.join(","));
    }
    if col.contains('/') {
        return Err(format!("subject {col}: no `/` in a name or an axis"));
    }
    Ok(col)
}

/// A dict key as `json.dumps` writes it.
fn json_key(v: &Value) -> Result<String> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Null => Ok("null".into()),
        Value::Bool(b) => Ok(b.to_string()),
        Value::Number(_) => Ok(py::py_repr(v)),
        _ => Err("unhashable type".into()),
    }
}

/// Python's `<` between two JSON values, or None where it raises.
fn py_lt(a: &Value, b: &Value) -> Option<bool> {
    py_cmp(a, b).map(|o| o == Ordering::Less)
}

fn py_cmp(a: &Value, b: &Value) -> Option<Ordering> {
    let as_num = |v: &Value| match v {
        Value::Bool(b) => Some(*b as i64 as f64),
        Value::Number(_) => Num::of(v).map(Num::f),
        _ => None,
    };
    match (a, b) {
        (Value::String(x), Value::String(y)) => Some(x.cmp(y)),
        (Value::Array(x), Value::Array(y)) => {
            for (p, q) in x.iter().zip(y) {
                if p != q {
                    return py_cmp(p, q);
                }
            }
            Some(x.len().cmp(&y.len()))
        }
        _ => as_num(a)?.partial_cmp(&as_num(b)?),
    }
}

/// `sorted(v)` if a list, else None.
fn sorted_list(v: Option<&Value>) -> Result<Value> {
    let Some(Value::Array(a)) = v else { return Ok(Value::Null) };
    let mut a = a.clone();
    for (i, x) in a.iter().enumerate() {
        for y in &a[i + 1..] {
            if py_lt(x, y).is_none() {
                return Err("'<' not supported between the list's items".into());
            }
        }
    }
    a.sort_by(|x, y| py_cmp(x, y).unwrap_or(Ordering::Equal));
    Ok(Value::Array(a))
}

pub fn conformance(rep: &Value) -> Result<Norm> {
    let rep = obj_of(rep)?;
    let mut norm = Norm::default();
    // (the row's subject, the shard's key, the claims)
    let mut subjects: Vec<(String, String, Option<&Value>)> = Vec::new();
    if let Some(Value::Array(list)) = rep.get("subjects") {
        for x in list {
            let x = obj_of(x)?;
            let col = claims_column(x.get("name"), x.get("axes"))?;
            subjects.push((col.clone(), col, x.get("claims")));
        }
        (norm.commit, norm.toolchain, norm.run) = envelope(rep);
    } else if let Some(Value::Array(list)) = rep.get("generators") {
        for g in list {
            let Some(name) = g.as_object().and_then(|g| g.get("name")) else {
                return Err("a generator needs a `name`".into());
            };
            subjects.push((py::py_str(name), json_key(name)?, g.get("support")));
        }
    } else if let Some(support @ Value::Object(_)) = rep.get("support") {
        let name = rep.get("runtime").filter(|r| truthy(r)).cloned().unwrap_or(Value::from("runtime"));
        subjects.push((py::py_str(&name), json_key(&name)?, Some(support)));
    } else {
        return Err("none of `subjects`, `generators` or `support`".into());
    }
    let mut shard = Map::new();
    for (subject, shard_key, support) in subjects {
        let mut sh = Map::new();
        for (feat, s) in items_or_empty(support, "support")? {
            let k = format!("{subject}/{feat}");
            let state = s.get("state").and_then(Value::as_str).filter(|x| STATES.contains(x));
            let state = state.map_or(Value::Null, Value::from);
            norm.rows.insert(key(&k, "state"), row(state.clone(), None, "state"));
            let empty = Map::new();
            let s = s.as_object().unwrap_or(&empty);
            let level = py::opt(&str_or_none(s.get("level")));
            if s.contains_key("level") {
                norm.rows.insert(key(&k, "level"), row(level.clone(), None, "state"));
            }
            let get = |f: &str| s.get(f).cloned().unwrap_or(Value::Null);
            sh.insert(
                feat.clone(),
                obj([
                    ("state", state),
                    ("level", level),
                    ("proven_by", sorted_list(s.get("proven_by"))?),
                    ("note", get("note")),
                    ("tracking", get("tracking")),
                    ("failing", sorted_list(s.get("failing"))?),
                ]),
            );
        }
        shard.insert(shard_key, Value::Object(sh));
    }
    norm.shard = obj([("subjects", Value::Object(shard))]);
    Ok(norm)
}

/// A `verdict` row beside every `state` row (DATA.md "Verdicts"). `versions`
/// are in order, since a verdict depends on the ones before it. An
/// acknowledged entry in `ledger` forgets that its claim was proven.
pub fn add_verdicts(versions: &mut [Version], features: &Map<String, Value>, ledger: Option<&[Map<String, Value>]>) {
    let mut acks: HashMap<String, HashSet<i64>> = HashMap::new();
    for e in ledger.unwrap_or(&[]) {
        if let Some(v) = e.get("version").and_then(Value::as_i64) {
            let k = format!("{}/{}", py::py_str(&e["subject"]), py::py_str(&e["feature"]));
            acks.entry(k).or_default().insert(v);
        }
    }
    let mut proven: HashSet<String> = HashSet::new();
    for (vi, v) in versions.iter_mut().enumerate() {
        let rows = &mut v.norm.rows;
        let keys: Vec<String> = rows.keys().filter(|(_, m)| m == "state").map(|(k, _)| k.clone()).collect();
        for k in keys {
            if acks.get(&k).is_some_and(|s| s.contains(&(vi as i64))) {
                proven.remove(&k);
            }
            let state = rows[&key(&k, "state")].value.as_str().map(str::to_string);
            let feat = k.split_once('/').map_or("", |(_, f)| f);
            let f = features.get(feat).and_then(Value::as_object);
            let levels: Option<Vec<&str>> = f
                .and_then(|f| f.get("levels"))
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect());
            let req = f.and_then(|f| f.get("requires")).and_then(Value::as_str);
            let mut level = rows.get(&key(&k, "level")).and_then(|r| r.value.as_str()).map(str::to_string);
            if let (Some(l), Some(ls)) = (&level, &levels)
                && !ls.is_empty()
                && !ls.contains(&l.as_str())
            {
                rows.insert(key(&k, "level"), row(Value::Null, None, "state"));
                level = None;
            }
            let mut verdict = match (state.as_deref(), req) {
                (Some("supported"), Some(req)) => {
                    let ls = levels.as_deref().unwrap_or(&[]);
                    let at = |x: &str| ls.iter().position(|l| *l == x);
                    let ok = level.as_deref().is_some_and(|l| at(l) >= at(req));
                    Some(if ok { "proven" } else { "unproven" }.to_string())
                }
                (Some("supported"), None) => Some("proven".to_string()),
                (s, _) => s.map(str::to_string),
            };
            if verdict.as_deref() == Some("proven") {
                proven.insert(k.clone());
            } else if verdict.is_some() && proven.contains(&k) {
                verdict = Some("regressed".into());
            }
            rows.insert(key(&k, "verdict"), row(py::opt(&verdict), None, "state"));
        }
    }
}

pub fn size(rep: &Value) -> Result<Norm> {
    let rep = obj_of(rep)?;
    let Some(arts) = rep.get("artifacts").and_then(Value::as_object) else {
        return Err("no `artifacts` object".into());
    };
    let mut norm = Norm::default();
    let mut shard = Map::new();
    for (aid, a) in arts {
        let Some(a) = a.as_object() else { return Err(format!("artifact {aid} is not an object")) };
        let (b, g) = (num(a.get("bytes")), num(a.get("gzip_bytes")));
        shard.insert(aid.clone(), obj([("bytes", b.clone()), ("gzip_bytes", g.clone())]));
        norm.rows.insert(key(aid, "bytes"), row(b, Some("bytes"), "number"));
        if a.contains_key("gzip_bytes") {
            norm.rows.insert(key(aid, "gzip_bytes"), row(g, Some("bytes"), "number"));
        }
    }
    norm.shard = obj([("artifacts", Value::Object(shard))]);
    (norm.commit, norm.toolchain, norm.run) = envelope(rep);
    Ok(norm)
}

pub fn compile(rep: &Value) -> Result<Norm> {
    let rep = obj_of(rep)?;
    let Some(units) = rep.get("units").and_then(Value::as_object) else {
        return Err("no `units` object".into());
    };
    let metric = match rep.get("runner") {
        None | Some(Value::Null) => "seconds".to_string(),
        Some(Value::String(s)) if s.is_empty() => "seconds".to_string(),
        Some(r) => format!("seconds@{}", py::py_str(r)),
    };
    let mut norm = Norm::default();
    for (krate, u) in units {
        let v = u.as_object().map_or(Value::Null, |u| num(u.get("seconds")));
        norm.rows.insert(key(krate, &metric), row(v, Some("s"), "number"));
    }
    norm.rows.insert(key("total", &metric), row(num(rep.get("total_seconds")), Some("s"), "number"));
    norm.shard = without(rep, &["format", "commit", "toolchain", "run"]);
    (norm.commit, norm.toolchain, norm.run) = envelope(rep);
    Ok(norm)
}

fn counts(c: &Value) -> Result<Map<String, Value>> {
    let Some(c) = c.as_object() else { return Err("coverage entry is not an object".into()) };
    let mut out = Map::new();
    for m in COVERAGE_METRICS {
        if let Some(v) = c.get(m).and_then(Value::as_object) {
            out.insert(m.into(), obj([("covered", num(v.get("covered"))), ("total", num(v.get("total")))]));
        }
    }
    if out.is_empty() {
        return Err("coverage entry has no counts".into());
    }
    Ok(out)
}

pub fn coverage(rep: &Value) -> Result<Norm> {
    let rep = obj_of(rep)?;
    let Some(totals) = rep.get("totals").filter(|t| t.is_object()) else {
        return Err("no `totals` object".into());
    };
    let totals = counts(totals)?;
    let mut units = Map::new();
    for (u, c) in items_or_empty(rep.get("units"), "units")? {
        units.insert(u.clone(), Value::Object(counts(c)?));
    }
    let mut norm = Norm::default();
    let all = std::iter::once(("total".to_string(), &totals))
        .chain(units.iter().map(|(u, c)| (u.clone(), c.as_object().expect("counts"))));
    for (k, c) in all {
        for (m, v) in c {
            let (cov, tot) = (Num::of(&v["covered"]), Num::of(&v["total"]));
            let pct = match (cov, tot) {
                (Some(c), Some(t)) if t.f() != 0.0 => py::float_value(py::round_f(c.f() / t.f() * 100.0, 2)),
                _ => Value::Null,
            };
            norm.rows.insert(key(&k, m), row(pct, Some("%"), "number"));
        }
    }
    norm.shard = obj([("totals", Value::Object(totals)), ("units", Value::Object(units))]);
    (norm.commit, norm.toolchain, norm.run) = envelope(rep);
    Ok(norm)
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

fn ts(s: &str) -> Option<DateTime<chrono::FixedOffset>> {
    DateTime::parse_from_rfc3339(s).ok()
}

/// One workflow run (GitHub API shape) as a Norm.
pub fn run(r: &Value) -> Norm {
    let get = |k: &str| r.get(k).cloned().unwrap_or(Value::Null);
    let name = Some(get("name")).filter(truthy).unwrap_or(Value::from("workflow"));
    let started = Some(get("run_started_at")).filter(truthy).unwrap_or(get("created_at"));
    let mut dur = Value::Null;
    if let (Some(s), Some(u)) =
        (started.as_str().filter(|s| !s.is_empty()), r.get("updated_at").and_then(Value::as_str))
        && let (Some(s), Some(u)) = (ts(s), ts(u))
    {
        dur = Value::from(((u - s).num_microseconds().unwrap_or(0) / 1_000_000).max(0));
    }
    let concl = get("conclusion");
    let verdict = match concl.as_str() {
        Some("success") => Value::from("pass"),
        Some("failure" | "timed_out") => Value::from("fail"),
        _ => Value::Null,
    };
    let attempt = get("run_attempt");
    let n = py::py_str(&name);
    let mut norm = Norm::default();
    norm.rows.insert(key(&n, "duration_s"), row(dur.clone(), Some("s"), "number"));
    norm.rows.insert(key(&n, "attempts"), row(attempt.clone(), None, "number"));
    norm.rows.insert(key(&n, "conclusion"), row(verdict, None, "verdict"));
    norm.shard = obj([
        ("workflow", name),
        ("event", get("event")),
        ("conclusion", concl),
        ("run_attempt", attempt),
        ("duration_s", dur),
        ("html_url", get("html_url")),
    ]);
    norm.commit = r.get("head_sha").and_then(Value::as_str).map(str::to_string);
    norm.run = get("html_url");
    norm
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn vals(n: &Norm) -> Vec<(Key, Value)> {
        n.rows.iter().map(|(k, r)| (k.clone(), r.value.clone())).collect()
    }

    #[test]
    fn bench_format2() {
        let n = bench(&json!({"benches": {"x": {"wall": {"value": 5, "runner": "ci-a", "spread": 1}}}})).unwrap();
        assert_eq!(vals(&n), vec![(key("x", "wall@ci-a"), json!(5))]);
        assert_eq!(n.rows[&key("x", "wall@ci-a")].unit.as_deref(), Some("wall"));
        assert_eq!(n.shard, json!({"benches": {"x": {"wall@ci-a": 5}}}));
    }

    #[test]
    fn bench_format2_spread() {
        let n = bench(&json!({"benches": {"x": {
            "wall_ns": {"value": 5, "runner": "gh", "spread": 0.01},
            "instructions": {"value": 7}}}}))
        .unwrap();
        assert_eq!(n.spread, HashMap::from([(key("x", "wall_ns@gh"), json!(0.01))]));
    }

    #[test]
    fn bench_format2_without_runner() {
        let n = bench(&json!({"benches": {"x": {
            "instructions": {"value": 9, "spread": 0}, "instructions-opt": {"value": 3, "runner": null}}}}))
        .unwrap();
        assert_eq!(vals(&n), vec![(key("x", "instructions"), json!(9)), (key("x", "instructions-opt"), json!(3))]);
        assert_eq!(n.rows[&key("x", "instructions-opt")].unit.as_deref(), Some("instructions-opt"));
    }

    #[test]
    fn bench_format1() {
        let n = bench(&json!({"commit": "ab", "benches": {"x": {"ir": 7}}})).unwrap();
        assert_eq!(vals(&n), vec![(key("x", "instructions"), json!(7))]);
        assert_eq!(n.rows[&key("x", "instructions")].unit.as_deref(), Some("instructions"));
        assert_eq!(n.commit.as_deref(), Some("ab"));
    }

    #[test]
    fn fuzz_error_target_is_all_nulls() {
        let n = fuzz(&json!({"targets": {"t": {"error": "x", "executions": 5}}})).unwrap();
        assert_eq!(
            vals(&n),
            ["executions", "corpus", "findings", "seconds"].map(|m| (key("t", m), Value::Null)).to_vec()
        );
    }

    #[test]
    fn proptest_verdicts() {
        let n =
            fuzz(&json!({"proptest": {"cases": 9, "properties": {"a": "pass", "b": "fail", "c": "weird"}}})).unwrap();
        assert_eq!(
            vals(&n),
            vec![
                (key("proptest/a", "verdict"), json!("pass")),
                (key("proptest/b", "verdict"), json!("fail")),
                (key("proptest/c", "verdict"), Value::Null),
                (key("proptest", "cases"), json!(9)),
            ]
        );
    }

    #[test]
    fn conformance_generators_shape() {
        let n = conformance(&json!({
            "features": [{"id": "f"}],
            "generators": [
                {"name": "rust", "support": {"f": {"state": "supported", "proven_by": ["b", "a"], "since": "1"}}},
                {"name": "ts", "support": {"f": {"state": "bogus"}}}]}))
        .unwrap();
        assert_eq!(vals(&n), vec![(key("rust/f", "state"), json!("supported")), (key("ts/f", "state"), Value::Null)]);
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
    fn sorted_lists_as_python() {
        assert_eq!(sorted_list(Some(&json!([2, 1.5, true]))).unwrap(), json!([true, 1.5, 2]));
        assert!(sorted_list(Some(&json!(["a", 1]))).is_err());
        assert!(sorted_list(Some(&json!([null, null]))).is_err());
        assert_eq!(sorted_list(Some(&json!([null]))).unwrap(), json!([null]));
    }

    #[test]
    fn acknowledged() {
        let run = |ledger: Option<Vec<Map<String, Value>>>| {
            let mut vs: Vec<Version> = ["supported", "partial", "supported", "partial"]
                .iter()
                .enumerate()
                .map(|(i, st)| {
                    let mut norm = Norm::default();
                    norm.rows.insert(key("s/f", "state"), row(json!(st), None, "state"));
                    Version::new(i.to_string(), i.to_string(), "d".into(), "c".into(), norm)
                })
                .collect();
            add_verdicts(&mut vs, &Map::new(), ledger.as_deref());
            vs.iter().map(|v| v.norm.rows[&key("s/f", "verdict")].value.clone()).collect::<Vec<_>>()
        };
        let ack = |vi: Value| json!({"subject": "s", "feature": "f", "version": vi}).as_object().unwrap().clone();
        assert_eq!(run(None), json!(["proven", "regressed", "proven", "regressed"]).as_array().unwrap().clone());
        // Forgotten from its version on; a later drop regresses again.
        assert_eq!(
            run(Some(vec![ack(json!(1))])),
            json!(["proven", "partial", "proven", "regressed"]).as_array().unwrap().clone()
        );
        assert_eq!(
            run(Some(vec![ack(Value::Null)])),
            json!(["proven", "regressed", "proven", "regressed"]).as_array().unwrap().clone()
        );
    }
}
