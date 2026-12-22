//! Catalogs (DATA.md "Catalogs") and ledgers (DATA.md "Ledgers").

//
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

//
use super::config::tables;
use super::{GLOB, UNRELEASED};
use crate::Result;

//
use serde::Serialize;
use serde_json::{Map, Value, json};

/// A catalog's features by id, in id order.
pub type Features = BTreeMap<String, Feature>;

/// A catalog's feature (DATA.md "Catalogs"); a retired one is a claimed id
/// no longer in it. It serializes as the index has it.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Feature {
    pub title: Value,

    pub description: Value,

    /// A level of `levels`.
    pub requires: Option<String>,

    /// Its ladder's levels, and the ones checked by fuzz: none without a ladder.
    pub levels: Option<Vec<String>>,

    pub checks: Option<BTreeMap<String, Check>>,

    /// Ids and globs, as written.
    pub tests: Option<Vec<String>>,

    /// `tests` expanded against the suite (see `expand_tests`); left out of
    /// the index, since it can be a suite's size.
    #[serde(skip)]
    pub required: Option<Vec<String>>,

    pub since: Option<String>,

    pub replaces: Option<Vec<String>>,

    pub parent: Option<String>,

    pub optional: bool,

    pub retired: bool,
}

/// A catalog's roles by id.
pub type Roles = BTreeMap<String, Role>;

/// A kind of implementation, and the features it answers for (DATA.md
/// "Roles"). It serializes as the index has it.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Role {
    pub title: Value,

    pub description: Value,

    /// Expanded (see `role_map`), sorted.
    pub features: BTreeSet<String>,

    pub replaces: Option<Vec<String>>,
}

/// What a conformance source is judged by.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub features: Features,

    pub roles: Roles,

    /// The project's releases, oldest first; None without a catalog.
    pub releases: Option<Vec<String>>,
}

/// A level checked by fuzz, no older than `within` days when given (DATA.md "Evidence").
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "by", rename = "fuzz")]
pub struct Check {
    pub within: Option<u64>,
}

/// A non-empty string field, or None.
fn text(t: &Map<String, Value>, k: &str) -> Option<String> {
    t.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
}

/// The features of a JSON catalog: a catalog whose features are under `features`.
pub fn feature_map(doc: &Value) -> Result<Features> {
    let items = doc.get("features").filter(|f| f.is_array()).ok_or("no `features` list")?;
    let mut doc = doc.as_object().cloned().unwrap_or_default();
    doc.insert("feature".into(), items.clone());
    catalog_map(&Value::Object(doc))
}

/// A ladder's level: its id, and its check (DATA.md "Evidence").
fn level(l: &Value) -> Option<(&str, Option<Check>)> {
    match l {
        Value::String(id) => Some((id, None)),
        Value::Object(t) => {
            let within = match t.get("within") {
                None => None,
                Some(w) => Some(w.as_u64().filter(|w| *w > 0)?),
            };
            match (t.get("id").and_then(Value::as_str), t.get("by")) {
                (Some(id), None) if within.is_none() => Some((id, None)),
                (Some(id), Some(Value::String(by))) if by == "fuzz" => Some((id, Some(Check { within }))),
                _ => None,
            }
        }
        _ => None,
    }
}

/// An optional field: `Some(None)` when absent, `Some(parsed)`, or None
/// when it doesn't parse.
fn field<T>(v: Option<&Value>, parse: impl FnOnce(&Value) -> Option<T>) -> Option<Option<T>> {
    match v {
        None => Some(None),
        Some(v) => parse(v).map(Some),
    }
}

/// The first of `xs` that is one before it.
fn repeated<'a>(xs: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let mut seen = HashSet::new();
    xs.into_iter().find(|x| !seen.insert(*x))
}

/// A catalog's features, `tests` as written (see `expand_tests`) and `since`
/// unchecked (see `check_since`). `replaces` names ids not in the catalog,
/// each once; a `parent` is in the catalog, and a part's id extends its
/// parent's.
pub fn catalog_map(doc: &Value) -> Result<Features> {
    let mut ladders: HashMap<String, (Vec<String>, BTreeMap<String, Check>)> = HashMap::new();
    for lad in tables(doc, "ladder")? {
        let raw = lad.get("levels").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        let levels: Vec<(&str, Option<Check>)> = raw.iter().filter_map(level).collect();
        let distinct = repeated(levels.iter().map(|(l, _)| *l)).is_none();
        match lad.get("id").and_then(Value::as_str) {
            Some(id) if !raw.is_empty() && levels.len() == raw.len() && distinct => {
                let ids = levels.iter().map(|(l, _)| l.to_string()).collect();
                let checks = levels.into_iter().filter_map(|(l, check)| Some((l.to_string(), check?))).collect();
                ladders.insert(id.into(), (ids, checks))
            }
            _ => {
                return Err(format!(
                    "ladder {:?}: needs an `id` and distinct `levels`, each a name or `{{ id, by: fuzz, within? }}`",
                    lad.get("id")
                ));
            }
        };
    }
    let mut out = Features::new();
    for f in tables(doc, "feature")? {
        let fid = text(f, "id")
            .filter(|id| !out.contains_key(id))
            .ok_or(format!("feature {:?}: needs a unique `id`", f.get("id")))?;
        let bad = |why: &str| format!("feature {fid}: {why}");
        let ladder = field(f.get("ladder"), |l| ladders.get(l.as_str()?))
            .ok_or_else(|| bad(&format!("unknown ladder {}", f["ladder"])))?;
        let requires = field(f.get("requires").filter(|r| !r.is_null()), |r| {
            r.as_str().filter(|r| ladder.is_some_and(|(ls, _)| ls.iter().any(|l| l == r))).map(str::to_string)
        })
        .ok_or_else(|| bad("`requires` must be a level of its ladder"))?;
        let tests = field(f.get("tests"), |t| strings(t).filter(|ts| !ts.is_empty()))
            .ok_or_else(|| bad("`tests` must be a non-empty list of ids or globs"))?;
        let since = field(f.get("since"), |v| v.as_str().filter(|v| !v.is_empty()).map(str::to_string))
            .ok_or_else(|| bad("`since` must be a release"))?;
        let replaces = field(f.get("replaces"), |r| {
            strings(r).filter(|ids| !ids.is_empty() && repeated(ids.iter().map(String::as_str)).is_none())
        })
        .ok_or_else(|| bad("`replaces` must be a non-empty list of distinct ids"))?;
        let parent = field(f.get("parent"), |p| {
            p.as_str().filter(|p| fid.strip_prefix(p).is_some_and(|r| r.starts_with('/'))).map(str::to_string)
        })
        .ok_or_else(|| bad(&format!("`parent` must be a feature whose id {fid} extends")))?;
        let optional = field(f.get("optional"), |o| o.as_bool().filter(|o| parent.is_some() || !o))
            .ok_or_else(|| bad("`optional` is true or false, on a feature with a `parent`"))?
            .unwrap_or(false);
        let feature = Feature {
            title: f.get("title").cloned().unwrap_or_else(|| json!(fid)),
            description: f.get("description").cloned().unwrap_or(Value::Null),
            requires,
            levels: ladder.map(|(ls, _)| ls.clone()),
            checks: ladder.map(|(_, cs)| cs.clone()),
            tests,
            since,
            replaces,
            parent,
            optional,
            ..Feature::default()
        };
        out.insert(fid, feature);
    }
    for (fid, f) in &out {
        // A part's parent is in the catalog; since a part's id extends its parent's, there's no cycle.
        if let Some(p) = f.parent.as_ref().filter(|p| !out.contains_key(*p)) {
            return Err(format!("feature {fid}: its parent {p} isn't in the catalog"));
        }
        // A feature replaces ids that have left the catalog.
        if let Some(old) = f.replaces.iter().flatten().find(|x| out.contains_key(*x)) {
            return Err(format!("feature {fid}: replaces {old}, which is still in the catalog"));
        }
    }
    Ok(out)
}

/// A catalog's roles, each one's `features` expanded against the catalog's
/// ids (globs as in `expand_tests`). A feature brings its parts, which it is
/// made of, and its parents, whose verdicts come from it. `replaces` names ids
/// no role has, each in one role: a report's role must read as one.
pub fn role_map(doc: &Value, features: &Features) -> Result<Roles> {
    let mut out = Roles::new();

    for r in tables(doc, "role")? {
        let rid = text(r, "id")
            .filter(|id| !out.contains_key(id))
            .ok_or(format!("role {:?}: needs a unique `id`", r.get("id")))?;
        let bad = |why: &str| format!("role {rid}: {why}");
        let named = r
            .get("features")
            .and_then(strings)
            .filter(|fs| !fs.is_empty())
            .ok_or_else(|| bad("`features` must be a non-empty list of ids or globs"))?;
        let replaces = field(r.get("replaces"), |r| {
            strings(r).filter(|ids| !ids.is_empty() && repeated(ids.iter().map(String::as_str)).is_none())
        })
        .ok_or_else(|| bad("`replaces` must be a non-empty list of distinct ids"))?;

        let mut within: BTreeSet<String> = BTreeSet::new();
        for n in &named {
            if !n.contains(['*', '?', '[']) {
                if !features.contains_key(n) {
                    return Err(bad(&format!("feature {n} isn't in the catalog")));
                }
                within.insert(n.clone());
                continue;
            }
            let pat = glob::Pattern::new(n).map_err(|e| bad(&format!("bad glob {n}: {e}")))?;
            let matched: Vec<&String> = features.keys().filter(|id| pat.matches_with(id, GLOB)).collect();
            if matched.is_empty() {
                return Err(bad(&format!("glob {n} matches no feature")));
            }
            within.extend(matched.into_iter().cloned());
        }

        let above =
            |id: &str| std::iter::successors(features[id].parent.as_deref(), |p| features[*p].parent.as_deref());
        let parts: Vec<String> = features.keys().filter(|id| above(id).any(|p| within.contains(p))).cloned().collect();
        let parents: Vec<String> = within.iter().flat_map(|id| above(id)).map(str::to_string).collect();
        within.extend(parts.into_iter().chain(parents));

        let role = Role {
            title: r.get("title").cloned().unwrap_or_else(|| json!(rid)),
            description: r.get("description").cloned().unwrap_or(Value::Null),
            features: within,
            replaces,
        };
        out.insert(rid, role);
    }

    let old: Vec<&str> = out.values().flat_map(|r| r.replaces.iter().flatten()).map(String::as_str).collect();
    if let Some(id) = old.iter().find(|id| out.contains_key(**id)) {
        return Err(format!("role {id} is replaced, but still in the catalog"));
    }
    if let Some(id) = repeated(old.iter().copied()) {
        return Err(format!("role {id} is replaced by more than one role"));
    }

    Ok(out)
}

/// Each feature's `since` names one of `releases` (the project's, oldest
/// first), or is `unreleased`: newer than every release. A part is no older
/// than its parent.
pub fn check_since(features: &Features, releases: &[String]) -> Result<()> {
    // A feature without `since` is older than every release.
    let rank = |f: &Feature| f.since.as_ref().map(|v| releases.iter().position(|r| r == v).unwrap_or(releases.len()));
    for (fid, f) in features {
        if let Some(v) = f.since.as_ref().filter(|v| *v != UNRELEASED && !releases.contains(v)) {
            return Err(format!("feature {fid}: `since` {v} isn't a release of the project, nor `{UNRELEASED}`"));
        }
    }
    for (fid, f) in features {
        if let Some(p) = &f.parent
            && rank(f) < rank(&features[p])
        {
            return Err(format!("feature {fid}: it is older than its parent {p} (`since`)"));
        }
    }
    Ok(())
}

/// A list of non-empty strings, or None.
fn strings(v: &Value) -> Option<Vec<String>> {
    v.as_array()?.iter().map(|x| x.as_str().filter(|s| !s.is_empty()).map(str::to_string)).collect()
}

/// A suite file (DATA.md "Catalogs"): a JSON array of distinct test ids.
pub fn suite(raw: &[u8]) -> Result<Vec<String>> {
    let doc: Value = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
    let ids = strings(&doc).ok_or("not an array of test ids")?;
    match repeated(ids.iter().map(String::as_str)) {
        Some(id) => Err(format!("{id} is listed twice")),
        None => Ok(ids),
    }
}

/// Each feature's `required`: its `tests` expanded against `suite`, sorted,
/// none without `tests`. A glob's `*` and `?` stay within a `/` segment,
/// `**` crosses them; an entry without `*`, `?` or `[` is an exact id.
pub fn expand_tests(features: &mut Features, suite: Option<&[String]>) -> Result<()> {
    let listed: HashSet<&str> = suite.into_iter().flatten().map(String::as_str).collect();
    for (fid, f) in features.iter_mut() {
        let Some(tests) = &f.tests else { continue };
        let mut required = BTreeSet::new();
        for t in tests {
            if !t.contains(['*', '?', '[']) {
                if suite.is_some() && !listed.contains(t.as_str()) {
                    return Err(format!("feature {fid}: test {t} isn't in the suite"));
                }
                required.insert(t.clone());
                continue;
            }
            let Some(suite) = suite else { return Err(format!("feature {fid}: glob {t} without a `suite`")) };
            let pat = glob::Pattern::new(t).map_err(|e| format!("feature {fid}: bad glob {t}: {e}"))?;
            let matched: Vec<&String> = suite.iter().filter(|id| pat.matches_with(id, GLOB)).collect();
            if matched.is_empty() {
                return Err(format!("feature {fid}: glob {t} matches no test in the suite"));
            }
            required.extend(matched.into_iter().cloned());
        }
        f.required = Some(required.into_iter().collect());
    }
    Ok(())
}

/// A bench ledger's `limits`: each gated metric's limit, in percent.
pub type Limits = BTreeMap<String, f64>;

/// A bench ledger's `limits` (DATA.md "Ledgers"), or None when it names none.
pub fn limits(doc: &Value) -> Result<Option<Limits>> {
    let Some(limits) = doc.get("limits") else { return Ok(None) };
    let bad = || "`limits` maps metric names to percentages, 0 or more".to_string();
    let limits = limits.as_object().ok_or_else(bad)?;

    limits
        .iter()
        .map(|(m, p)| p.as_f64().filter(|p| *p >= 0.0 && !m.is_empty()).map(|p| (m.clone(), p)).ok_or_else(bad))
        .collect::<Result<_>>()
        .map(Some)
}

/// The accepted-regressions ledger's entries, without their version; its
/// `limits` are checked, and read at each version by `limits`.
pub fn normalise_ledger(doc: &Value) -> Result<Vec<Map<String, Value>>> {
    limits(doc)?;
    let mut out = Vec::new();
    for kind in ["accepted", "removed"] {
        for e in tables(doc, kind)? {
            let (Some(pr), Some(bench)) = (e.get("pr").and_then(Value::as_i64), e.get("bench").and_then(Value::as_str))
            else {
                return Err(format!("a `{kind}` entry without `pr` or `bench`"));
            };
            let metric = text(e, "metric").filter(|_| kind == "accepted");
            if kind == "accepted" && metric.is_none() {
                return Err("an `accepted` entry without `metric`".into());
            }
            let max = e.get("max_percent").filter(|m| kind == "accepted" && m.is_number());
            let renamed = text(e, "renamed_to").filter(|_| kind == "removed");
            let entry = json!({"kind": kind, "pr": pr, "bench": bench, "metric": metric, "max_percent": max,
                               "renamed_to": renamed, "reason": text(e, "reason")});
            out.push(entry.as_object().expect("an object").clone());
        }
    }
    Ok(out)
}

/// A conformance ledger's `acknowledged` entries, without their version.
pub fn normalise_acknowledged(doc: &Value) -> Result<Vec<Map<String, Value>>> {
    tables(doc, "acknowledged")?
        .into_iter()
        .map(|e| {
            let (subject, feature) =
                (e.get("subject").and_then(Value::as_str), e.get("feature").and_then(Value::as_str));
            let (pr, commit) = (e.get("pr"), e.get("commit"));
            let ok = subject.is_some()
                && feature.is_some()
                && pr.is_some() != commit.is_some()
                && pr.is_none_or(Value::is_i64)
                && commit.is_none_or(Value::is_string);
            if !ok {
                return Err("an `acknowledged` entry needs `subject`, `feature`, and `pr` or `commit`".to_string());
            }
            let entry = json!({"kind": "acknowledged", "subject": subject, "feature": feature,
                               "pr": pr, "commit": commit, "reason": text(e, "reason")});
            Ok(entry.as_object().expect("an object").clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_errors() {
        let lad = json!([{"id": "l", "levels": ["a", "b"]}]);
        for doc in [
            json!({"ladder": [{"id": "l", "levels": []}]}),
            json!({"ladder": [{"id": "l", "levels": ["a", "a"]}]}),
            json!({"ladder": [{"id": "l", "levels": ["a", {"id": "a", "by": "fuzz"}]}]}),
            json!({"ladder": [{"id": "l", "levels": [{"id": "a", "by": "test"}]}]}),
            json!({"ladder": [{"id": "l", "levels": [{"by": "fuzz"}]}]}),
            json!({"ladder": [{"id": "l", "levels": [{"id": "a", "by": "fuzz", "within": 0}]}]}),
            json!({"ladder": [{"id": "l", "levels": [{"id": "a", "within": 3}]}]}),
            json!({"ladder": lad, "feature": [{"id": "f", "ladder": "nope"}]}),
            json!({"ladder": lad, "feature": [{"id": "f", "ladder": "l", "requires": "c"}]}),
            json!({"ladder": lad, "feature": [{"id": "f", "requires": "a"}]}),
            json!({"ladder": lad, "feature": [{"id": "f"}, {"id": "f"}]}),
            json!({"feature": [{"id": "f", "tests": []}]}),
            json!({"feature": [{"id": "f", "tests": "a"}]}),
            json!({"feature": [{"id": "f", "tests": ["a", ""]}]}),
            json!({"feature": [{"id": "f", "since": ""}]}),
            json!({"feature": [{"id": "f", "since": 1}]}),
            json!({"feature": [{"id": "f", "replaces": []}]}),
            json!({"feature": [{"id": "f", "replaces": ["a", "a"]}]}),
            json!({"feature": [{"id": "f", "replaces": "a"}]}),
            json!({"feature": [{"id": "f", "replaces": ["g"]}, {"id": "g"}]}),
            json!({"feature": [{"id": "f/g", "parent": "f"}]}),
            json!({"feature": [{"id": "f"}, {"id": "g", "parent": "f"}]}),
            json!({"feature": [{"id": "f"}, {"id": "fg", "parent": "f"}]}),
            json!({"feature": [{"id": "f"}, {"id": "f/g", "parent": 1}]}),
            json!({"feature": [{"id": "f", "parent": "f"}]}),
            json!({"feature": [{"id": "f", "optional": true}]}),
            json!({"feature": [{"id": "f"}, {"id": "f/g", "parent": "f", "optional": "yes"}]}),
        ] {
            assert!(catalog_map(&doc).is_err(), "{doc}");
        }
    }

    #[test]
    fn json_catalogs_carry_ladders() {
        let doc = json!({"ladder": [{"id": "l", "levels": ["a", {"id": "b", "by": "fuzz", "within": 7}, {"id": "c"}]}],
                         "features": [{"id": "f", "title": "F", "ladder": "l", "requires": "b"}, {"id": "g"}]});

        let m = feature_map(&doc).unwrap();
        assert_eq!(
            json!(m["f"]),
            json!({"title": "F", "description": null, "requires": "b", "levels": ["a", "b", "c"],
                   "checks": {"b": {"by": "fuzz", "within": 7}}, "tests": null, "since": null, "replaces": null,
                   "parent": null, "optional": false, "retired": false})
        );

        assert!(m["g"].levels.is_none() && m["g"].checks.is_none());
        assert!(feature_map(&json!({"features": [{"id": "f", "ladder": "l"}]})).is_err());
    }

    #[test]
    fn since_and_replaces() {
        let doc = json!({"feature": [{"id": "f", "since": "1.0", "replaces": ["e", "d"]}, {"id": "g", "since": "unreleased"},
                                     {"id": "h", "replaces": ["d"]}]});
        let m = catalog_map(&doc).unwrap();
        let j = |id: &str| json!(m[id]);
        assert_eq!((&j("f")["since"], &j("f")["replaces"]), (&json!("1.0"), &json!(["e", "d"])));
        assert_eq!((&j("h")["since"], &j("g")["replaces"]), (&Value::Null, &Value::Null));

        let releases = ["0.9".to_string(), "1.0".to_string()];
        assert_eq!(check_since(&m, &releases), Ok(()));
        assert!(check_since(&m, &releases[..1]).unwrap_err().contains("feature f: `since` 1.0"));
    }

    #[test]
    fn parents_and_parts() {
        let doc = json!({"feature": [{"id": "c", "since": "1.0"}, {"id": "c/a", "parent": "c"},
                                     {"id": "c/a/x", "parent": "c/a", "optional": true}, {"id": "c/b", "parent": "c", "optional": false}]});

        let m = catalog_map(&doc).unwrap();
        let of = |id: &str| (json!(m[id].parent), json!(m[id].optional));

        assert_eq!(
            [of("c"), of("c/a"), of("c/a/x"), of("c/b")],
            [
                (Value::Null, json!(false)),
                (json!("c"), json!(false)),
                (json!("c/a"), json!(true)),
                (json!("c"), json!(false))
            ]
        );

        let releases = ["0.9".to_string(), "1.0".to_string()];

        // `c/a` has no `since`, so it's older than `c`.
        assert!(check_since(&m, &releases).unwrap_err().contains("feature c/a: it is older than its parent c"));

        let doc = json!({"feature": [{"id": "c", "since": "0.9"}, {"id": "c/a", "parent": "c", "since": "1.0"},
                                     {"id": "c/b", "parent": "c", "since": "unreleased"}]});

        assert_eq!(check_since(&catalog_map(&doc).unwrap(), &releases), Ok(()));
    }

    #[test]
    fn roles() {
        let features = json!([{"id": "a"}, {"id": "b-1"}, {"id": "b-2"}, {"id": "c"}, {"id": "c/x", "parent": "c"},
                              {"id": "c/y", "parent": "c"}, {"id": "c/y/z", "parent": "c/y"}]);
        let map = |roles: Value| {
            let doc = json!({"feature": features, "role": roles});
            role_map(&doc, &catalog_map(&doc).unwrap())
        };
        let of = |named: Value| json!(map(json!([{"id": "r", "features": named}])).unwrap()["r"].features);

        assert_eq!(of(json!(["a", "b-*"])), json!(["a", "b-1", "b-2"]));
        // A feature brings its parts, and its parents but not their other parts.
        assert_eq!(of(json!(["c"])), json!(["c", "c/x", "c/y", "c/y/z"]));
        assert_eq!(of(json!(["c/x"])), json!(["c", "c/x"]));
        assert_eq!(of(json!(["c/y"])), json!(["c", "c/y", "c/y/z"]));

        assert_eq!(
            json!(map(json!([{"id": "r", "features": ["a"], "replaces": ["q"]}])).unwrap()),
            json!({"r": {"title": "r", "description": null, "features": ["a"], "replaces": ["q"]}})
        );
        assert!(map(json!([])).unwrap().is_empty());

        for roles in [
            json!([{"features": ["a"]}]),
            json!([{"id": "r"}]),
            json!([{"id": "r", "features": []}]),
            json!([{"id": "r", "features": "a"}]),
            json!([{"id": "r", "features": ["nope"]}]),
            json!([{"id": "r", "features": ["n*"]}]),
            json!([{"id": "r", "features": ["[a"]}]),
            json!([{"id": "r", "features": ["a"]}, {"id": "r", "features": ["a"]}]),
            json!([{"id": "r", "features": ["a"], "replaces": ["r"]}]),
            json!([{"id": "r", "features": ["a"], "replaces": ["q"]}, {"id": "s", "features": ["a"], "replaces": ["q"]}]),
        ] {
            assert!(map(roles.clone()).is_err(), "{roles}");
        }
    }

    #[test]
    fn acknowledged_errors() {
        for doc in [
            json!({"acknowledged": [{"subject": "s", "feature": "f"}]}),
            json!({"acknowledged": [{"subject": "s", "feature": "f", "pr": 1, "commit": "a"}]}),
            json!({"acknowledged": [{"subject": "s", "feature": "f", "pr": true}]}),
            json!({"acknowledged": [{"feature": "f", "pr": 1}]}),
            json!({"acknowledged": {}}),
        ] {
            assert!(normalise_acknowledged(&doc).is_err(), "{doc}");
        }
    }

    #[test]
    fn bench_ledgers() {
        let doc = json!({"limits": {"instructions": 1, "wall_ns@dedicated": 0.5},
                         "accepted": [{"pr": 7, "bench": "a", "metric": "instructions", "max_percent": 1.5}],
                         "removed": [{"pr": 8, "bench": "b", "metric": "instructions", "renamed_to": "c"}]});
        assert_eq!(
            limits(&doc),
            Ok(Some(Limits::from([("instructions".into(), 1.0), ("wall_ns@dedicated".into(), 0.5)])))
        );
        assert_eq!(limits(&json!({"accepted": []})), Ok(None));
        let entries: Vec<Value> = normalise_ledger(&doc).unwrap().into_iter().map(Value::Object).collect();
        assert_eq!(
            entries,
            [
                json!({"kind": "accepted", "pr": 7, "bench": "a", "metric": "instructions", "max_percent": 1.5,
                       "renamed_to": null, "reason": null}),
                json!({"kind": "removed", "pr": 8, "bench": "b", "metric": null, "max_percent": null,
                       "renamed_to": "c", "reason": null})
            ]
        );

        for doc in [
            json!({"limits": {"instructions": -1}}),
            json!({"limits": {"instructions": "1%"}}),
            json!({"limits": {"": 1}}),
            json!({"limits": [1]}),
            json!({"limits": null}),
            json!({"accepted": [{"pr": 7, "bench": "a", "max_percent": 1.5}]}),
        ] {
            assert!(normalise_ledger(&doc).is_err(), "{doc}");
        }
    }

    #[test]
    fn suites() {
        assert_eq!(suite(br#"["a", "b/c"]"#), Ok(vec!["a".to_string(), "b/c".to_string()]));

        for raw in [&br#"{"a": 1}"#[..], br#"["a", "a"]"#, br#"["a", ""]"#, br#"[1]"#, b"nope"] {
            assert!(suite(raw).is_err(), "{}", String::from_utf8_lossy(raw));
        }
    }

    #[test]
    fn tests_expand_against_the_suite() {
        let expand = |tests: Value, suite: Option<&[&str]>| {
            let mut fs = catalog_map(&json!({"feature": [{"id": "f", "tests": tests}, {"id": "g"}]})).unwrap();
            let suite: Option<Vec<String>> = suite.map(|s| s.iter().map(|x| x.to_string()).collect());
            expand_tests(&mut fs, suite.as_deref()).map(|()| (json!(fs["f"].required), json!(fs["g"].required)))
        };

        let suite: &[&str] = &["t/a", "t/b", "t/deep/c", "u/d"];
        assert_eq!(expand(json!(["t/*"]), Some(suite)), Ok((json!(["t/a", "t/b"]), Value::Null)));
        assert_eq!(expand(json!(["t/**"]), Some(suite)), Ok((json!(["t/a", "t/b", "t/deep/c"]), Value::Null)));
        assert_eq!(expand(json!(["u/d", "t/?"]), Some(suite)), Ok((json!(["t/a", "t/b", "u/d"]), Value::Null)));
        assert_eq!(expand(json!(["x", "y"]), None), Ok((json!(["x", "y"]), Value::Null)));

        for (tests, suite) in [
            (json!(["t/*"]), None),
            (json!(["x"]), Some(suite)),
            (json!(["v/*"]), Some(suite)),
            (json!(["t/[a"]), Some(suite)),
        ] {
            assert!(expand(tests.clone(), suite).is_err(), "{tests}");
        }
    }
}
