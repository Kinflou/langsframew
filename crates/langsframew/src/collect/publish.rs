//! Writing the dataset (DATA.md "Output layout").

use super::git::Tag;
use super::normalise::add_verdicts;
use super::{Key, UNRELEASED, Version, summary};
use crate::py::{self, obj, opt};
use regex::Regex;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

static INT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(0|[1-9][0-9]*)$").unwrap());

/// What `publish_source` needs to know about a source.
pub struct Meta {
    pub id: String,
    pub kind: String,
    pub title: Value,
    pub repo: String,
    pub repo_url: Value,
    pub branch: Value,
    pub path: Value,
    pub matrix: Value,
}

/// Write `v` as `<directory>/<stem>.<hash>.json`; return the relative path.
pub fn put(out: &Path, directory: &str, stem: &str, v: &Value) -> std::io::Result<String> {
    let data = py::dumps(v);
    let hash: String = Sha256::digest(&data).iter().take(6).map(|b| format!("{b:02x}")).collect();
    let rel = format!("{directory}/{stem}.{hash}.json");
    let path = out.join(&rel);
    std::fs::create_dir_all(path.parent().expect("a parent"))?;
    std::fs::write(path, data)?;
    Ok(rel)
}

/// `(group, param)` of a metric key.
pub fn split_key(key: &str) -> (Value, Value) {
    match key.rsplit_once('/') {
        None => (Value::Null, Value::Null),
        Some((group, last)) => {
            let param =
                if INT_RE.is_match(last) { last.parse::<u64>().map_or(Value::Null, Value::from) } else { Value::Null };
            (Value::from(group), param)
        }
    }
}

/// Which way is an improvement: "higher", "lower", or none.
fn better(kind: &str, metric: &str, typ: &str) -> Value {
    if typ == "verdict" || typ == "state" {
        Value::Null
    } else if kind == "coverage" || (kind == "fuzz" && (metric == "executions" || metric == "corpus")) {
        "higher".into()
    } else {
        "lower".into()
    }
}

/// Label `versions` (already in order, `.cycle` set), write the source's
/// files under `<out>/sources/<id>/`, return the index's relative path.
/// `tags` maps a released cycle to its tag.
pub fn publish_source(
    out: &Path,
    src: &Meta,
    versions: &mut [Version],
    tags: &HashMap<String, Tag>,
    features: Option<&Map<String, Value>>,
    ledger: Option<&[Map<String, Value>]>,
) -> std::io::Result<String> {
    let base = format!("sources/{}", src.id);
    if src.kind == "conformance" {
        add_verdicts(versions, features.unwrap_or(&Map::new()), ledger);
    }
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut last: Vec<(String, usize)> = Vec::new();
    for (i, v) in versions.iter_mut().enumerate() {
        let n = counts.entry(v.cycle.clone()).or_default();
        *n += 1;
        v.label = format!("{}-dev.{n}", v.cycle);
        v.release = None;
        match last.iter_mut().find(|(c, _)| *c == v.cycle) {
            Some(x) => x.1 = i,
            None => last.push((v.cycle.clone(), i)),
        }
    }
    for (cycle, i) in &last {
        if cycle != UNRELEASED {
            versions[*i].release = Some(cycle.clone());
        }
    }

    let mut defs: BTreeMap<Key, (Option<String>, &'static str)> = BTreeMap::new();
    for v in versions.iter() {
        for (k, r) in &v.norm.rows {
            defs.entry(k.clone()).or_insert((r.unit.clone(), r.typ));
        }
    }
    let order: Vec<&Key> = defs.keys().collect();
    let metrics: Vec<Value> = defs
        .iter()
        .map(|((key, metric), (unit, typ))| {
            let (group, param) = split_key(key);
            obj([
                ("key", key.as_str().into()),
                ("metric", metric.as_str().into()),
                ("unit", opt(unit)),
                ("type", (*typ).into()),
                ("group", group),
                ("param", param),
                ("better", better(&src.kind, metric, typ)),
            ])
        })
        .collect();

    let spread_keys: HashSet<&Key> = versions.iter().flat_map(|v| v.norm.spread.keys()).collect();
    let chunk = |name: &str, idxs: &[usize]| -> std::io::Result<String> {
        let values: Vec<Value> = order
            .iter()
            .map(|m| {
                idxs.iter().map(|&j| versions[j].norm.rows.get(*m).map_or(Value::Null, |r| r.value.clone())).collect()
            })
            .collect();
        let mut doc = obj([("versions", idxs.to_vec().into()), ("values", values.into())]);
        if !spread_keys.is_empty() {
            let spread: Vec<Value> = order
                .iter()
                .map(|m| {
                    if spread_keys.contains(m) {
                        idxs.iter().map(|&j| versions[j].norm.spread.get(*m).cloned().unwrap_or(Value::Null)).collect()
                    } else {
                        Value::Null
                    }
                })
                .collect();
            doc["spread"] = spread.into();
        }
        put(out, &base, name, &doc)
    };

    let mut index_versions = Vec::new();
    for v in versions.iter() {
        let shard = put(out, &format!("{base}/v"), &v.id, &v.norm.shard)?;
        index_versions.push(obj([
            ("id", v.id.as_str().into()),
            ("commit", v.commit.as_str().into()),
            ("date", v.date.as_str().into()),
            ("cycle", v.cycle.as_str().into()),
            ("label", v.label.as_str().into()),
            ("release", opt(&v.release)),
            ("run", v.norm.run.clone()),
            ("toolchain", opt(&v.norm.toolchain)),
            ("shard", shard.into()),
        ]));
    }

    let mut present: Vec<&String> = versions.iter().map(|v| &v.cycle).collect();
    present.sort();
    present.dedup();
    let mut released: Vec<&String> = present.iter().copied().filter(|c| *c != UNRELEASED).collect();
    released.sort_by(|a, b| (&tags[*a].date, a).cmp(&(&tags[*b].date, b)));
    let idxs_of = |c: &str| -> Vec<usize> { (0..versions.len()).filter(|&i| versions[i].cycle == c).collect() };
    let mut cycles = Vec::new();
    for c in released {
        let t = &tags[c];
        cycles.push(obj([
            ("id", c.as_str().into()),
            ("tag", t.name.as_str().into()),
            ("date", t.date.as_str().into()),
            ("chunk", chunk(&format!("cycle-{c}"), &idxs_of(c))?.into()),
        ]));
    }
    if present.iter().any(|c| *c == UNRELEASED) {
        cycles.push(obj([
            ("id", UNRELEASED.into()),
            ("tag", Value::Null),
            ("date", Value::Null),
            ("chunk", chunk(&format!("cycle-{UNRELEASED}"), &idxs_of(UNRELEASED))?.into()),
        ]));
    }
    let rel: Vec<usize> = (0..versions.len()).filter(|&i| versions[i].release.is_some()).collect();
    let releases = chunk("releases", &rel)?;

    let conformance = src.kind == "conformance";
    let index = obj([
        ("id", src.id.as_str().into()),
        ("kind", src.kind.as_str().into()),
        ("title", src.title.clone()),
        ("repo", src.repo.as_str().into()),
        ("repo_url", src.repo_url.clone()),
        ("branch", src.branch.clone()),
        ("path", src.path.clone()),
        ("matrix", src.matrix.clone()),
        ("versions", index_versions.into()),
        ("cycles", cycles.into()),
        ("releases", releases.into()),
        ("metrics", metrics.into()),
        (
            "features",
            if conformance { features.map_or(Value::Null, |f| Value::Object(f.clone())) } else { Value::Null },
        ),
        ("ledger", ledger.map_or(Value::Null, |l| l.iter().cloned().map(Value::Object).collect())),
    ]);
    put(out, &base, "index", &index)
}

/// Remove stale hashed files; only ever touches `<out>/sources`.
pub fn reset_out(out: &Path) -> std::io::Result<()> {
    let _ = std::fs::remove_dir_all(out.join("sources"));
    std::fs::create_dir_all(out)
}

fn now_utc() -> String {
    let t = match std::env::var("SOURCE_DATE_EPOCH").ok().and_then(|e| e.parse::<i64>().ok()) {
        Some(e) => chrono::DateTime::from_timestamp(e, 0).expect("a timestamp in range"),
        None => chrono::Utc::now(),
    };
    t.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn write_manifest(out: &Path, entries: &[Value], project: &Value, matrices: &Value) -> std::io::Result<()> {
    let manifest = obj([
        ("format", super::FORMAT.into()),
        ("generated", now_utc().into()),
        ("sources", entries.to_vec().into()),
        ("summary", summary::write_summary(out, entries)?.into()),
        ("project", project.clone()),
        ("matrices", matrices.clone()),
    ]);
    std::fs::write(out.join("manifest.json"), py::dumps(&manifest))
}

pub fn manifest_entry(src: &Meta, index: Result<String, String>) -> Value {
    let mut e = obj([
        ("id", src.id.as_str().into()),
        ("kind", src.kind.as_str().into()),
        ("title", src.title.clone()),
        ("repo", src.repo.as_str().into()),
        ("matrix", src.matrix.clone()),
    ]);
    match index {
        Ok(index) => {
            e["status"] = "ok".into();
            e["index"] = index.into();
        }
        Err(reason) => {
            e["status"] = "unpublished".into();
            e["reason"] = reason.into();
        }
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn split_keys() {
        assert_eq!(
            split_key("ffi/abi/enc/datagram@2/message/4096"),
            (json!("ffi/abi/enc/datagram@2/message"), json!(4096))
        );
        assert_eq!(split_key("a/b"), (json!("a"), Value::Null));
        assert_eq!(split_key("a/007"), (json!("a"), Value::Null));
        assert_eq!(split_key("a"), (Value::Null, Value::Null));
    }
}
