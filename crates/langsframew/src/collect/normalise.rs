//! Each kind's report, normalised to rows (DATA.md, per kind).

use super::{Key, Norm, Row, UNRELEASED, Version, prefix};
use chrono::DateTime;
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};

pub const STATES: [&str; 4] = ["supported", "partial", "ignored", "unsupported"];
pub const VERDICTS: [&str; 6] = ["proven", "unproven", "regressed", "partial", "ignored", "unsupported"];
/// The verdict of a feature newer than the version a subject was checked against.
pub const NA: &str = "n/a";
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
    let version = |v: Option<&Value>, what: &str| match v {
        None => Ok(None),
        Some(Value::String(v)) if !v.is_empty() => Ok(Some(v.clone())),
        Some(_) => Err(format!("{what} is a version")),
    };
    let against = version(rep.get("against"), "`against`")?;
    // Each subject's `against`: its axis, else the report's.
    let mut checked = Map::new();
    let mut subjects: Vec<(String, Option<&Value>)> = Vec::new();
    for x in list {
        let x = object(x)?;
        let col = claims_column(x.get("name"), x.get("axes"))?;
        if let Some(v) = version(x.get("axes").and_then(|a| a.get("against")), "an `against` axis")?.or(against.clone())
        {
            checked.insert(col.clone(), json!(v));
        }
        subjects.push((col, x.get("claims")));
    }
    let mut norm = Norm::default().envelope(rep);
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
    norm.shard = json!({ "subjects": shard, "against": checked, "evidence": {"fuzz": null} });
    Ok(norm)
}

/// Seconds from `a` to `b` (ISO 8601 dates), or None when one doesn't parse.
fn seconds(a: &str, b: &str) -> Option<i64> {
    let at = |d: &str| DateTime::parse_from_rfc3339(d).ok();
    Some((at(b)? - at(a)?).num_seconds())
}

/// Why a `by: fuzz` level's check fails (DATA.md "Evidence"); empty when it
/// passes. `fuzz` is the evidence source's version the check reads: `None`
/// without a source, `Some(None)` when it has no version yet; `within` the
/// level's greatest age, in days before `date`, the claim's version's.
fn fuzz_check(fuzz: Option<Option<&Version>>, within: Option<u64>, date: &str, named: &Value) -> Vec<Value> {
    let why = |key: Option<&str>, reason: &str| json!({"key": key, "reason": reason});
    let Some(fuzz) = fuzz else { return vec![why(None, "no source")] };
    let Some(fv) = fuzz else { return vec![why(None, "no version")] };
    if within.is_some_and(|w| seconds(&fv.date, date).is_none_or(|s| s > w as i64 * 86_400)) {
        return vec![why(None, "stale")];
    }
    let named: Vec<&str> = named.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if named.is_empty() {
        return vec![why(None, "none named")];
    }
    let reason = |k: &str| {
        let get = |m: &str| fv.norm.rows.get(&key(k, m)).map(|r| &r.value).filter(|v| !v.is_null());
        if k.starts_with("proptest/") {
            return get("verdict").map_or(Some("missing"), |v| (v != "pass").then_some("failing"));
        }
        match (get("executions").and_then(Value::as_f64), get("findings").and_then(Value::as_f64)) {
            (None, _) | (_, None) => Some("missing"),
            (Some(e), _) if e <= 0.0 => Some("not run"),
            (_, Some(f)) if f > 0.0 => Some("findings"),
            _ => None,
        }
    };
    named.iter().filter_map(|k| reason(k).map(|r| why(Some(k), r))).collect()
}

/// Lower each `level` row to the claim's checked level (DATA.md "Evidence"),
/// and fill the shard's `level`, `lowered` and `evidence`. `fuzz` is the
/// versions of the `evidence.fuzz` source, `None` without one or when it's
/// unpublished.
pub fn check_levels(versions: &mut [Version], features: &Map<String, Value>, fuzz: Option<&[Version]>) {
    let none = Value::Null;
    for v in versions.iter_mut() {
        // The fuzz source's newest version on or before this one.
        let fv = fuzz.map(|f| f.iter().rev().find(|x| x.date <= v.date));
        v.norm.shard["evidence"] = json!({"fuzz": fv.flatten().map(|x| &x.id)});
        let claims: Vec<String> = v.norm.rows.keys().filter(|(_, m)| m == "level").map(|(k, _)| k.clone()).collect();
        for k in claims {
            let (subject, feat) = k.split_once('/').expect("a claim's key is <subject>/<feature>");
            let f = features.get(feat).unwrap_or(&none);
            let levels: Vec<&str> = f["levels"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let reported = v.norm.rows[&key(&k, "level")].value.clone();
            let claim = &mut v.norm.shard["subjects"][subject][feat];
            let (level, lowered) = match (reported.as_str(), levels.is_empty()) {
                (None, _) | (Some(_), true) => (reported, Value::Null),
                (Some(l), false) => match levels.iter().position(|x| *x == l) {
                    None => (Value::Null, Value::Null), // a level off the feature's ladder counts as none
                    Some(at) => {
                        let failed = levels[..=at].iter().enumerate().find_map(|(i, lv)| {
                            let check = &f["checks"][lv];
                            let why = match check["by"].as_str() {
                                Some("fuzz") => fuzz_check(fv, check["within"].as_u64(), &v.date, &claim["fuzzed_by"]),
                                _ => Vec::new(),
                            };
                            (!why.is_empty()).then_some((i, why))
                        });
                        match failed {
                            None => (reported.clone(), Value::Null),
                            Some((i, why)) => (
                                i.checked_sub(1).map_or(Value::Null, |j| json!(levels[j])),
                                json!({"from": l, "level": levels[i], "why": why}),
                            ),
                        }
                    }
                },
            };
            (claim["level"], claim["lowered"]) = (level.clone(), lowered);
            v.norm.rows.insert(key(&k, "level"), Row { value: level, unit: None, typ: "state" });
        }
    }
}

/// Claims under a feature's former ids read as it (DATA.md "Renames"): an
/// id in one feature's `replaces` is renamed to it, in each version's rows
/// and shard and in `acknowledged` ledger entries; an id in several (a split)
/// isn't. Every other claimed id not in the catalog joins it as retired. A
/// subject claiming two of a feature's ids in one version is an error.
pub fn rename(
    versions: &mut [Version],
    features: &mut Map<String, Value>,
    ledger: Option<&mut [Map<String, Value>]>,
) -> Result<()> {
    let mut holders: HashMap<&str, Vec<&str>> = HashMap::new();
    for (fid, f) in features.iter() {
        for old in f["replaces"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            holders.entry(old).or_default().push(fid);
        }
    }
    let to: HashMap<String, String> =
        holders.into_iter().filter(|(_, h)| h.len() == 1).map(|(old, h)| (old.into(), h[0].into())).collect();
    let mut claimed = BTreeSet::new();
    for v in versions.iter_mut() {
        // The id each claim reads as, and the one it was made under.
        let mut seen: HashMap<String, &str> = HashMap::new();
        for (k, _) in v.norm.rows.keys().filter(|(_, m)| m == "state") {
            let (subject, feat) = k.split_once('/').expect("a claim's key is <subject>/<feature>");
            let now = to.get(feat).map_or(feat, String::as_str);
            if let Some(other) = seen.insert(format!("{subject}/{now}"), feat) {
                let at = prefix(&v.id, 10);
                return Err(format!("version {at}: {subject} claims both {other} and {feat}, which are {now}"));
            }
            claimed.insert(now.to_string());
        }
        let moved: Vec<Key> = v
            .norm
            .rows
            .keys()
            .filter(|(k, _)| k.split_once('/').is_some_and(|(_, f)| to.contains_key(f)))
            .cloned()
            .collect();
        for (k, m) in moved {
            let (subject, feat) = k.split_once('/').expect("a claim's key");
            let row = v.norm.rows.swap_remove(&(k.clone(), m.clone())).expect("a row");
            v.norm.rows.insert((format!("{subject}/{}", to[feat]), m), row);
            if let Some(claims) = v.norm.shard["subjects"].get_mut(subject).and_then(Value::as_object_mut)
                && let Some(c) = claims.remove(feat)
            {
                claims.insert(to[feat].clone(), c);
            }
        }
    }
    for e in ledger.into_iter().flatten() {
        if let Some(now) = e.get("feature").and_then(Value::as_str).and_then(|f| to.get(f)) {
            e.insert("feature".into(), json!(now));
        }
    }
    for f in features.values_mut() {
        f["retired"] = json!(false);
    }
    for id in claimed {
        if !features.contains_key(&id) {
            let f = json!({"title": id, "description": null, "requires": null, "levels": null, "checks": null,
                           "tests": null, "required": null, "since": null, "replaces": null, "parent": null,
                           "optional": false, "retired": true});
            features.insert(id, f);
        }
    }
    Ok(())
}

/// Which features apply to each subject (DATA.md "Catalog versions"): one
/// whose `since` is later than the version the subject was checked against
/// (the shard's `against`) is `n/a` when the subject doesn't claim it, a
/// `verdict` row with no `state`, and flagged `premature` when it does.
/// `releases` are the project's, oldest first; `unreleased` is newer than
/// all of them. An `against` naming neither is an error.
pub fn applies(versions: &mut [Version], features: &Map<String, Value>, releases: &[String]) -> Result<()> {
    let rank = |v: &str| if v == UNRELEASED { Some(releases.len()) } else { releases.iter().position(|r| r == v) };
    let since: Vec<(&String, &str, usize)> = features
        .iter()
        .filter_map(|(fid, f)| f["since"].as_str().map(|s| (fid, s, rank(s).expect("`since` is checked"))))
        .collect();
    for v in versions.iter_mut() {
        let checked = std::mem::take(&mut v.norm.shard["against"]);
        for (subject, against) in checked.as_object().into_iter().flatten() {
            let against = against.as_str().expect("a version");
            let Some(at) = rank(against) else {
                let at = prefix(&v.id, 10);
                return Err(format!(
                    "version {at}: {subject} is checked against {against}, not a release of the project nor `{UNRELEASED}`"
                ));
            };
            for &(fid, s, _) in since.iter().filter(|(_, _, from)| *from > at) {
                let k = format!("{subject}/{fid}");
                match v.norm.shard["subjects"][subject].get_mut(fid.as_str()) {
                    Some(c) => c["flags"] = json!({"premature": [s]}),
                    None => v.norm.row(key(&k, "verdict"), json!(NA), None, "state"),
                }
            }
        }
        v.norm.shard["against"] = checked;
    }
    Ok(())
}

/// The `acknowledged` ledger entries, as `(<subject>/<feature>, version)`.
fn acknowledged(ledger: Option<&[Map<String, Value>]>) -> HashSet<(String, usize)> {
    let mut acks = HashSet::new();
    for e in ledger.unwrap_or(&[]) {
        let get = |k: &str| e.get(k).cloned().unwrap_or(Value::Null);
        if let (Some(s), Some(f), Some(v)) = (get("subject").as_str(), get("feature").as_str(), get("version").as_u64())
        {
            acks.insert((format!("{s}/{f}"), v as usize));
        }
    }
    acks
}

/// A `verdict` row beside every `state` row (DATA.md "Verdicts"). `versions`
/// are in order, since a verdict depends on the ones before it. An
/// acknowledged entry in `ledger` forgets that its claim was proven. A
/// `supported` claim with `failing` tests is `unproven` and flagged
/// `contradicted`; a `proven` one whose `proven_by` lost ids since the
/// version before is flagged `weakened`, unless acknowledged there. Each flag
/// is a row, and the shard's `flags` names its ids. A feature's `required`
/// tests (`catalog::expand_tests`) must all be in `proven_by` or `failing`
/// for a `supported` claim to be `proven`; the shard's `absent` lists the
/// rest, and such a feature is never `weakened`.
pub fn add_verdicts(versions: &mut [Version], features: &Map<String, Value>, ledger: Option<&[Map<String, Value>]>) {
    let acks = acknowledged(ledger);
    let mut proven: HashSet<String> = HashSet::new();
    // Each claim's `proven_by` at the last version that had it.
    let mut before: HashMap<String, Vec<Value>> = HashMap::new();
    let none = Value::Null;
    for (vi, v) in versions.iter_mut().enumerate() {
        let (rows, shard) = (&mut v.norm.rows, &mut v.norm.shard);
        let claims: Vec<String> = rows.keys().filter(|(_, m)| m == "state").map(|(k, _)| k.clone()).collect();
        for k in claims {
            if acks.contains(&(k.clone(), vi)) {
                proven.remove(&k);
            }
            let (subject, feat) = k.split_once('/').unwrap_or(("", ""));
            let claim = shard.get_mut("subjects").and_then(|s| s.get_mut(subject)).and_then(|s| s.get_mut(feat));
            let f = features.get(feat).unwrap_or(&none);
            let levels: Vec<&str> = f["levels"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let at = |l: &str| levels.iter().position(|x| *x == l);
            let level = rows.get(&key(&k, "level")).and_then(|r| r.value.as_str()).map(str::to_string);
            let state = rows[&key(&k, "state")].value.as_str().map(str::to_string);
            let mut verdict = match (state.as_deref(), f["requires"].as_str()) {
                (Some("supported"), Some(req)) if level.as_deref().and_then(at) >= at(req) => Some("proven".into()),
                (Some("supported"), Some(_)) => Some("unproven".into()),
                (Some("supported"), None) => Some("proven".into()),
                (s, _) => s.map(str::to_string),
            };
            if let Some(c) = claim {
                let ids = |f: &str| c[f].as_array().cloned().unwrap_or_default();
                // Flags set before verdicts (`premature`), then this one's.
                let mut flags = c["flags"].as_object().cloned().unwrap_or_default();
                if state.as_deref() == Some("supported") && !ids("failing").is_empty() {
                    verdict = Some("unproven".into());
                    flags.insert("contradicted".into(), json!(ids("failing")));
                }
                let now = ids("proven_by");
                let kept: HashSet<&str> = now.iter().filter_map(Value::as_str).collect();
                // The catalog's tests decide: every one ran, and none failed (`contradicted` above).
                if let Some(required) = f["required"].as_array() {
                    let failing = ids("failing");
                    let ran = |t: &&Value| t.as_str().is_some_and(|t| kept.contains(t)) || failing.contains(t);
                    let absent: Vec<&Value> = required.iter().filter(|t| !ran(t)).collect();
                    if state.as_deref() == Some("supported") && !absent.is_empty() {
                        verdict = Some("unproven".into());
                    }
                    c["absent"] = json!(absent);
                }
                let was = before.insert(k.clone(), now.clone()).unwrap_or_default();
                let lost: Vec<&Value> = was.iter().filter(|x| !x.as_str().is_some_and(|x| kept.contains(x))).collect();
                let weakened = verdict.as_deref() == Some("proven") && f["required"].is_null() && !lost.is_empty();
                if weakened && !acks.contains(&(k.clone(), vi)) {
                    flags.insert("weakened".into(), json!(lost));
                }
                for flag in flags.keys() {
                    rows.insert(key(&k, flag), Row { value: json!(true), unit: None, typ: "state" });
                }
                c["flags"] = if flags.is_empty() { Value::Null } else { Value::Object(flags) };
            }
            if verdict.as_deref() == Some("proven") {
                proven.insert(k.clone());
            } else if verdict.is_some() && proven.contains(&k) {
                verdict = Some("regressed".into());
            }
            rows.insert(key(&k, "verdict"), Row { value: json!(verdict), unit: None, typ: "state" });
        }
    }
}

/// Each parent's verdict from its parts (DATA.md "Composition"), after
/// `add_verdicts`. A part counts when it's required and applies to the version
/// (not `n/a`, nor `premature`); a parent with counted parts, one of them
/// claimed, is `proven` when they all are, `partial` when some are and
/// `unproven` when none is, and the shard's `parts` names which. A parent the
/// subject claims keeps its own verdict, flagged `contradicted` when the parts
/// disagree on `proven`. A parent that was `proven`, either way, and isn't now
/// is `regressed`, unless acknowledged.
pub fn roll_up(versions: &mut [Version], features: &Map<String, Value>, ledger: Option<&[Map<String, Value>]>) {
    let mut parts: HashMap<&str, Vec<&str>> = HashMap::new();
    for (fid, f) in features {
        if let Some(p) = f["parent"].as_str() {
            let required = parts.entry(p).or_default();
            if f["optional"] != true {
                required.push(fid);
            }
        }
    }
    // A part's id extends its parent's, so the deepest parents come first and
    // a part that is a parent is decided before its own parent.
    let mut parents: Vec<&str> = parts.keys().copied().collect();
    parents.sort_by_key(|p| (std::cmp::Reverse(p.matches('/').count()), *p));
    let acks = acknowledged(ledger);
    let mut proven: HashSet<String> = HashSet::new();
    for (vi, v) in versions.iter_mut().enumerate() {
        let (rows, shard) = (&mut v.norm.rows, &mut v.norm.shard);
        let subjects: Vec<String> =
            shard["subjects"].as_object().into_iter().flatten().map(|(s, _)| s.clone()).collect();
        for subject in &subjects {
            for &p in &parents {
                let k = format!("{subject}/{p}");
                if acks.contains(&(k.clone(), vi)) {
                    proven.remove(&k);
                }
                let verdict_of = |id: &str| {
                    rows.get(&key(format!("{subject}/{id}"), "verdict"))
                        .and_then(|r| r.value.as_str())
                        .map(str::to_string)
                };
                let mut verdict = verdict_of(p);
                if verdict.as_deref() == Some(NA) {
                    continue;
                }
                let premature = |id: &str| !shard["subjects"][subject][id]["flags"]["premature"].is_null();
                let counted: Vec<(&str, Option<String>)> = parts[p]
                    .iter()
                    .map(|c| (*c, verdict_of(c)))
                    .filter(|(c, vd)| vd.as_deref() != Some(NA) && !premature(c))
                    .collect();
                if counted.iter().any(|(_, vd)| vd.is_some()) {
                    let (yes, no): (Vec<_>, Vec<_>) =
                        counted.iter().partition(|(_, vd)| vd.as_deref() == Some("proven"));
                    let ids = |xs: &[&(&str, Option<String>)]| -> Vec<String> {
                        xs.iter().map(|(c, _)| c.to_string()).collect()
                    };
                    let (yes, no) = (ids(&yes), ids(&no));
                    let rolled = match (yes.is_empty(), no.is_empty()) {
                        (_, true) => "proven",
                        (false, false) => "partial",
                        (true, false) => "unproven",
                    };
                    shard["parts"][subject][p] = json!({"proven": yes, "missing": no});
                    match shard["subjects"][subject].get_mut(p) {
                        None => verdict = Some(rolled.into()),
                        Some(claim) if (verdict.as_deref() == Some("proven")) != (rolled == "proven") => {
                            // The parts that disagree; a claim its failing tests contradict keeps those.
                            let disagree = if rolled == "proven" { yes } else { no };
                            match claim["flags"].as_object_mut() {
                                Some(f) => {
                                    f.entry("contradicted").or_insert(json!(disagree));
                                }
                                None => claim["flags"] = json!({"contradicted": disagree}),
                            }
                            rows.insert(key(&k, "contradicted"), Row { value: json!(true), unit: None, typ: "state" });
                        }
                        Some(_) => {}
                    }
                }
                let Some(vd) = verdict else { continue };
                let vd = if vd == "proven" {
                    proven.insert(k.clone());
                    vd
                } else if proven.contains(&k) {
                    "regressed".into()
                } else {
                    vd
                };
                rows.insert(key(&k, "verdict"), Row { value: json!(vd), unit: None, typ: "state" });
            }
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

    /// A conformance version at `date` with one claim per `(feature, claim)`.
    fn claims_at(date: &str, claims: Value) -> Version {
        let n = conformance(&json!({"subjects": [{"name": "r", "claims": claims}]})).unwrap();
        Version::new(date.into(), date.into(), date.into(), "unreleased".into(), n)
    }

    #[test]
    fn checked_levels() {
        let fuzz_rep = json!({"targets": {"ok": {"executions": 9, "findings": 0}, "idle": {"executions": 0, "findings": 0},
                                          "crash": {"executions": 9, "findings": 2}, "broken": {"error": "x"}},
                              "proptest": {"cases": 1, "properties": {"p": "pass", "q": "fail"}}});
        let day = |d: u32| format!("2026-01-{d:02}T09:00:00Z");
        let fv = Version::new("f1".into(), "c".into(), day(2), "unreleased".into(), fuzz(&fuzz_rep).unwrap());
        // `h` takes fuzzing no older than a day
        let features: Map<String, Value> = [("f", Value::Null), ("g", Value::Null), ("h", json!(1))]
            .map(|(f, within)| {
                let checks = json!({"fuzzed": {"by": "fuzz", "within": within}});
                (f.to_string(), json!({"levels": ["builds", "fuzzed", "beyond"], "checks": checks}))
            })
            .into_iter()
            .collect();
        let at = |l: &str, by: Value| json!({"state": "supported", "level": l, "fuzzed_by": by});
        let mut vs = [
            claims_at(&day(1), json!({"f": at("fuzzed", json!(["ok"]))})),
            claims_at(
                &day(3),
                json!({
                "f": at("beyond", json!(["ok", "proptest/p"])),
                "g": at("fuzzed", json!(["idle", "crash", "broken", "nope", "proptest/q", "proptest/r"])),
                "h": at("fuzzed", json!(["ok"]))}),
            ),
            claims_at(
                &day(4),
                json!({"f": at("builds", Value::Null), "g": at("fuzzed", Value::Null),
                                      "h": at("fuzzed", json!(["ok"]))}),
            ),
        ];
        check_levels(&mut vs, &features, Some(std::slice::from_ref(&fv)));
        let claim = |v: &Version, f: &str| v.norm.shard["subjects"]["r"][f].clone();
        let why = |c: Value| c["lowered"]["why"].clone();
        // Before the fuzz source's first version there's nothing to read.
        assert_eq!(vs[0].norm.shard["evidence"], json!({"fuzz": null}));
        assert_eq!(claim(&vs[0], "f")["level"], "builds");
        assert_eq!(why(claim(&vs[0], "f")), json!([{"key": null, "reason": "no version"}]));
        // A level above a checked one passes through it.
        assert_eq!(vs[1].norm.shard["evidence"], json!({"fuzz": "f1"}));
        assert_eq!((&claim(&vs[1], "f")["level"], &claim(&vs[1], "f")["lowered"]), (&json!("beyond"), &Value::Null));
        assert_eq!(claim(&vs[1], "g")["lowered"]["from"], "fuzzed");
        assert_eq!(claim(&vs[1], "g")["reported_level"], "fuzzed");
        assert_eq!(vs[1].norm.rows[&key("r/g", "level")].value, "builds");
        let reasons: Vec<(Value, Value)> = why(claim(&vs[1], "g"))
            .as_array()
            .unwrap()
            .iter()
            .map(|w| (w["key"].clone(), w["reason"].clone()))
            .collect();
        assert_eq!(
            reasons,
            [
                ("broken", "missing"),
                ("crash", "findings"),
                ("idle", "not run"),
                ("nope", "missing"),
                ("proptest/q", "failing"),
                ("proptest/r", "missing")
            ]
            .map(|(k, r)| (json!(k), json!(r)))
        );
        // An unchecked level stands; a checked one needs its targets named.
        assert_eq!(claim(&vs[2], "f")["lowered"], Value::Null);
        assert_eq!(why(claim(&vs[2], "g")), json!([{"key": null, "reason": "none named"}]));
        // A day old is fresh enough for `h`; two days isn't.
        assert_eq!(claim(&vs[1], "h")["lowered"], Value::Null);
        assert_eq!(why(claim(&vs[2], "h")), json!([{"key": null, "reason": "stale"}]));
        // Without a fuzz source, every check fails.
        check_levels(&mut vs[1..2], &features, None);
        assert_eq!(why(claim(&vs[1], "f")), json!([{"key": null, "reason": "no source"}]));
        assert_eq!(claim(&vs[1], "f")["level"], "builds");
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
    fn renames_and_retired() {
        let mut features = crate::collect::catalog::catalog_map(&json!({"feature": [
            {"id": "new", "replaces": ["old"]}, {"id": "a", "replaces": ["split"]}, {"id": "b", "replaces": ["split"]},
            {"id": "keep"}]}))
        .unwrap();
        let at = |id: &str, claims: Value| {
            let n = conformance(&json!({"subjects": [{"name": "r", "claims": claims}]})).unwrap();
            Version::new(id.into(), id.into(), id.into(), "unreleased".into(), n)
        };
        let sup = json!({"state": "supported"});
        let mut vs = [
            at("v1", json!({"old": sup, "split": sup, "gone": sup})),
            at("v2", json!({"new": {"state": "partial"}, "keep": sup})),
        ];
        let ack = json!({"kind": "acknowledged", "subject": "r", "feature": "old", "pr": 1, "commit": null,
                         "reason": null, "version": null});
        let mut ledger = vec![ack.as_object().unwrap().clone()];
        rename(&mut vs, &mut features, Some(&mut ledger)).unwrap();
        assert!(
            vs[0].norm.rows.contains_key(&key("r/new", "state"))
                && !vs[0].norm.rows.contains_key(&key("r/old", "state"))
        );
        assert_eq!(vs[0].norm.shard["subjects"]["r"]["new"]["state"], "supported");
        assert!(vs[0].norm.shard["subjects"]["r"].get("old").is_none());
        assert_eq!(ledger[0]["feature"], "new");
        let retired: Vec<&str> =
            features.iter().filter(|(_, f)| f["retired"] == true).map(|(id, _)| id.as_str()).collect();
        assert_eq!(retired, ["gone", "split"]);
        assert_eq!(features["new"]["retired"], false);
        // The history carries over the rename: proven under `old`, partial under `new`.
        add_verdicts(&mut vs, &features, None);
        assert_eq!(vs[1].norm.rows[&key("r/new", "verdict")].value, "regressed");

        let mut clash = [at("v3", json!({"old": sup, "new": sup}))];
        let err = rename(&mut clash, &mut features, None).unwrap_err();
        assert!(err.contains("r claims both new and old, which are new"), "{err}");
    }

    #[test]
    fn against_and_na() {
        let features = crate::collect::catalog::catalog_map(&json!({"feature": [
            {"id": "old"}, {"id": "mid", "since": "1.0"}, {"id": "new", "since": "unreleased"}]}))
        .unwrap();
        let releases = ["0.9".to_string(), "1.0".to_string()];
        let at = |id: &str, rep: Value| {
            Version::new(id.into(), id.into(), id.into(), "unreleased".into(), conformance(&rep).unwrap())
        };
        let sup = json!({"state": "supported"});
        let mut vs = [
            // `r` against 0.9 claims `new` (premature) but not `mid` (n/a); `s`'s axis overrides.
            at(
                "v1",
                json!({"against": "0.9", "subjects": [{"name": "r", "claims": {"old": sup, "new": sup}},
                                                            {"name": "s", "axes": {"against": "1.0"}, "claims": {"mid": sup}}]}),
            ),
            // `r` moves back to 0.9 after proving `mid` against 1.0: `n/a`, not `regressed`.
            at("v2", json!({"against": "1.0", "subjects": [{"name": "r", "claims": {"mid": sup}}]})),
            at("v3", json!({"against": "0.9", "subjects": [{"name": "r", "claims": {}}]})),
            at("v4", json!({"subjects": [{"name": "r", "claims": {"mid": {"state": "partial"}}}]})),
        ];
        assert_eq!(vs[0].norm.shard["against"], json!({"r": "0.9", "s[against=1.0]": "1.0"}));
        applies(&mut vs, &features, &releases).unwrap();
        add_verdicts(&mut vs, &features, None);
        let verdict = |v: &Version, k: &str| v.norm.rows.get(&key(k, "verdict")).map(|r| r.value.clone());
        assert_eq!(verdict(&vs[0], "r/mid"), Some(json!(NA)));
        assert_eq!(verdict(&vs[0], "r/new"), Some(json!("proven")));
        assert_eq!(vs[0].norm.rows[&key("r/new", "premature")].value, true);
        assert_eq!(vs[0].norm.shard["subjects"]["r"]["new"]["flags"], json!({"premature": ["unreleased"]}));
        assert_eq!(verdict(&vs[0], "s[against=1.0]/new"), Some(json!(NA)));
        assert_eq!(verdict(&vs[0], "s[against=1.0]/mid"), Some(json!("proven")));
        assert_eq!(verdict(&vs[2], "r/mid"), Some(json!(NA)));
        // Without `against` every feature applies: the drop from `proven` is a regression.
        assert_eq!(verdict(&vs[3], "r/mid"), Some(json!("regressed")));
        assert_eq!(verdict(&vs[3], "r/new"), None);

        let mut bad = [at("v5", json!({"against": "2.0", "subjects": [{"name": "r"}]}))];
        assert!(applies(&mut bad, &features, &releases).unwrap_err().contains("r is checked against 2.0"));
        for rep in
            [json!({"against": 1, "subjects": []}), json!({"subjects": [{"name": "r", "axes": {"against": ""}}]})]
        {
            assert!(conformance(&rep).is_err(), "{rep}");
        }
    }

    #[test]
    fn roll_ups() {
        let features = crate::collect::catalog::catalog_map(&json!({"feature": [
            {"id": "c"}, {"id": "c/a", "parent": "c"}, {"id": "c/b", "parent": "c"},
            {"id": "c/b/x", "parent": "c/b"}, {"id": "c/b/y", "parent": "c/b", "optional": true},
            {"id": "c/n", "parent": "c", "since": "unreleased"},
            {"id": "d"}, {"id": "d/o", "parent": "d", "optional": true}, {"id": "e"}]}))
        .unwrap();
        let sup = json!({"state": "supported"});
        let at = |id: &str, claims: Value| {
            let rep = json!({"against": "1.0", "subjects": [{"name": "r", "claims": claims}]});
            Version::new(id.into(), id.into(), id.into(), "unreleased".into(), conformance(&rep).unwrap())
        };
        let mut vs = [
            // `c/b/y` is optional and `c/n` n/a: neither decides.
            at("v1", json!({"c/a": sup, "c/b/x": sup, "d/o": sup})),
            at("v2", json!({"c/a": sup, "c/b/x": {"state": "partial"}})),
            // `c`'s own claim against its parts, acknowledged.
            at("v3", json!({"c": {"state": "unsupported"}, "c/a": sup, "c/b/x": sup})),
            at("v4", json!({"e": sup})),
        ];
        let ack = json!({"subject": "r", "feature": "c", "version": 2}).as_object().unwrap().clone();
        applies(&mut vs, &features, &["1.0".to_string()]).unwrap();
        add_verdicts(&mut vs, &features, Some(std::slice::from_ref(&ack)));
        roll_up(&mut vs, &features, Some(&[ack]));
        let row = |v: &Version, f: &str, m: &str| v.norm.rows.get(&key(format!("r/{f}"), m)).map(|r| r.value.clone());
        let verdicts = |f: &str| vs.iter().map(|v| row(v, f, "verdict")).collect::<Vec<_>>();
        let s = |x: &str| Some(json!(x));
        assert_eq!(verdicts("c/b"), [s("proven"), s("regressed"), s("proven"), None]);
        assert_eq!(verdicts("c"), [s("proven"), s("regressed"), s("unsupported"), None]);
        assert_eq!(verdicts("d"), [None, None, None, None]);
        assert_eq!(vs[0].norm.shard["parts"]["r"]["c"], json!({"proven": ["c/a", "c/b"], "missing": []}));
        assert_eq!(vs[1].norm.shard["parts"]["r"]["c"], json!({"proven": ["c/a"], "missing": ["c/b"]}));
        assert_eq!(vs[0].norm.shard["subjects"]["r"].get("c"), None);
        assert_eq!(row(&vs[2], "c", "contradicted"), Some(json!(true)));
        assert_eq!(vs[2].norm.shard["subjects"]["r"]["c"]["flags"], json!({"contradicted": ["c/a", "c/b"]}));
        assert_eq!(row(&vs[2], "c", "state"), s("unsupported"));
        assert_eq!(row(&vs[0], "c", "state"), None);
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

    #[test]
    fn failing_contradicts_supported() {
        let claims = [
            ("ok", json!({"state": "supported", "level": "passes", "proven_by": ["a"], "failing": []})),
            ("bad", json!({"state": "supported", "level": "passes", "proven_by": ["a", "b"], "failing": ["b"]})),
            ("loose", json!({"state": "supported", "proven_by": ["a"], "failing": ["a"]})),
            ("part", json!({"state": "partial", "failing": ["b"]})),
        ];
        let rep =
            json!({"subjects": [{"name": "s", "claims": Map::from_iter(claims.clone().map(|(f, c)| (f.into(), c)))}]});
        let mut vs = vec![Version::new("0".into(), "0".into(), "d".into(), "c".into(), conformance(&rep).unwrap())];
        let lad = json!({"levels": ["builds", "passes"], "requires": "passes"});
        add_verdicts(&mut vs, &Map::from_iter(["ok", "bad", "part"].map(|f| (f.into(), lad.clone()))), None);
        let n = &vs[0].norm;
        let row = |f: &str, m: &str| n.rows.get(&key(format!("s/{f}"), m)).map(|r| r.value.clone());
        assert_eq!(
            claims.clone().map(|(f, _)| row(f, "verdict")),
            [Some(json!("proven")), Some(json!("unproven")), Some(json!("unproven")), Some(json!("partial"))]
        );
        assert_eq!(claims.map(|(f, _)| row(f, "contradicted")), [None, Some(json!(true)), Some(json!(true)), None]);
        let flags = |f: &str| n.shard["subjects"]["s"][f]["flags"].clone();
        assert_eq!(
            (flags("ok"), flags("bad"), flags("part")),
            (Value::Null, json!({"contradicted": ["b"]}), Value::Null)
        );
    }

    #[test]
    fn weakened_when_proven_by_shrinks() {
        let run = |claims: &[Value], ledger: Option<Vec<Map<String, Value>>>| {
            let mut vs: Vec<Version> = claims
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let rep = json!({"subjects": [{"name": "s", "claims": {"f": c}}]});
                    Version::new(i.to_string(), i.to_string(), "d".into(), "c".into(), conformance(&rep).unwrap())
                })
                .collect();
            add_verdicts(&mut vs, &Map::new(), ledger.as_deref());
            vs.iter()
                .map(|v| {
                    (
                        v.norm.rows.contains_key(&key("s/f", "weakened")),
                        v.norm.shard["subjects"]["s"]["f"]["flags"].clone(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let sup = |ids: &[&str], failing: &[&str]| json!({"state": "supported", "proven_by": ids, "failing": failing});
        let shrinks = [sup(&["a", "b"], &[]), sup(&["a"], &[]), sup(&["a"], &[]), sup(&["a", "c"], &[])];
        let weak = |ids: &[&str]| (true, json!({"weakened": ids}));
        let clear = (false, Value::Null);
        assert_eq!(run(&shrinks, None), [clear.clone(), weak(&["b"]), clear.clone(), clear.clone()]);
        let ack = json!({"subject": "s", "feature": "f", "version": 1}).as_object().unwrap().clone();
        assert_eq!(run(&shrinks, Some(vec![ack])), [clear.clone(), clear.clone(), clear.clone(), clear.clone()]);
        // A failing test deleted: contradicted, then proven with less behind it.
        assert_eq!(
            run(&[sup(&["a", "c"], &["c"]), sup(&["a"], &[])], None),
            [(false, json!({"contradicted": ["c"]})), weak(&["c"])]
        );
        // Only a proven claim is flagged.
        assert_eq!(
            run(&[sup(&["a", "b"], &[]), json!({"state": "partial", "proven_by": ["a"]})], None),
            [clear.clone(), clear]
        );
    }

    #[test]
    fn catalog_tests_decide() {
        let run = |claims: &[Value]| {
            let mut vs: Vec<Version> = claims
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let rep = json!({"subjects": [{"name": "s", "claims": {"f": c}}]});
                    Version::new(i.to_string(), i.to_string(), "d".into(), "c".into(), conformance(&rep).unwrap())
                })
                .collect();
            let f = json!({"levels": ["builds", "passes"], "requires": "passes", "required": ["t/a", "t/b"]});
            add_verdicts(&mut vs, &Map::from_iter([("f".to_string(), f)]), None);
            vs.iter()
                .map(|v| {
                    let c = &v.norm.shard["subjects"]["s"]["f"];
                    (v.norm.rows[&key("s/f", "verdict")].value.clone(), c["absent"].clone(), c["flags"].clone())
                })
                .collect::<Vec<_>>()
        };
        let sup = |ids: &[&str]| json!({"state": "supported", "level": "passes", "proven_by": ids});
        assert_eq!(
            run(&[sup(&["t/a", "t/b", "x"]), sup(&["t/a"]), json!({"state": "partial", "proven_by": ["t/b"]})]),
            [
                (json!("proven"), json!([]), Value::Null),
                // Lost `t/b`: not `weakened`, since the catalog decides; `regressed`, since it was proven.
                (json!("regressed"), json!(["t/b"]), Value::Null),
                (json!("regressed"), json!(["t/a"]), Value::Null),
            ]
        );
    }
}
