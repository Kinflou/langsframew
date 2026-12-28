//! Writing the dataset (DATA.md "Output layout").

//
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

//
use super::catalog::Catalog;
use super::config::Component;
use super::git::Tag;
use super::{Key, UNRELEASED, Version, summary, warn};

//
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

/// What `publish_source` needs to know about a source.
pub struct Meta {
    pub id: String,
    pub kind: String,
    pub title: Value,
    pub repo: String,
    pub repo_url: String,
    pub branch: String,
    pub path: Option<String>,
    pub matrix: Value,

    /// Conformance: `{fuzz, bench}`, the evidence sources' ids; null for other kinds.
    pub evidence: Value,
}

/// Write `v` as `<directory>/<stem>.<hash>.json` (minified, keys sorted);
/// return the relative path.
pub fn put(out: &Path, directory: &str, stem: &str, v: &Value) -> std::io::Result<String> {
    let data = serde_json::to_vec(v)?;
    let hash: String = Sha256::digest(&data)[..6].iter().map(|b| format!("{b:02x}")).collect();
    let rel = format!("{directory}/{stem}.{hash}.json");
    let path = out.join(&rel);
    std::fs::create_dir_all(path.parent().expect("a parent"))?;
    std::fs::write(path, data)?;

    Ok(rel)
}

/// `(group, param)` of a metric key: `a/b/16` is `("a/b", 16)`.
pub fn split_key(key: &str) -> (Option<&str>, Option<u64>) {
    let Some((group, last)) = key.rsplit_once('/') else { return (None, None) };
    let canonical = last == "0" || (!last.starts_with('0') && last.bytes().all(|b| b.is_ascii_digit()));

    (Some(group), if canonical { last.parse().ok() } else { None })
}

/// Which way is an improvement: "higher", "lower", or none.
pub(crate) fn better(kind: &str, metric: &str, typ: &str) -> Option<&'static str> {
    match (kind, metric, typ) {
        (_, _, "verdict" | "state") => None,
        ("coverage", _, _) | ("fuzz", "executions" | "corpus", _) => Some("higher"),
        // How long and how much a run tested, not how well it went.
        ("fuzz", "seconds" | "cases", _) => None,
        _ => Some("lower"),
    }
}

/// Label `versions` (in order, `.cycle` set, a conformance source's judged),
/// write the source's files under `<out>/sources/<id>/`, return the index's
/// relative path. `tags` maps a released cycle to its tag; `steps` are a
/// bench source's (see `steps::steps`).
pub fn publish_source(
    out: &Path,
    src: &Meta,
    versions: &mut [Version],
    tags: &HashMap<String, Tag>,
    catalog: Option<&Catalog>,
    ledger: Option<&[Map<String, Value>]>,
    steps: Option<&[Value]>,
) -> std::io::Result<String> {
    let base = format!("sources/{}", src.id);
    let mut count: HashMap<String, usize> = HashMap::new();

    for v in versions.iter_mut() {
        let n = count.entry(v.cycle.clone()).or_default();
        *n += 1;
        v.label = format!("{}-dev.{n}", v.cycle);
    }

    // A released cycle's last version is the release.
    let mut seen = HashSet::new();

    for v in versions.iter_mut().rev() {
        v.release = (v.cycle != UNRELEASED && seen.insert(v.cycle.clone())).then(|| v.cycle.clone());
    }

    if src.kind != "ci" {
        for v in versions.iter_mut() {
            v.norm.shard["locations"] = std::mem::take(&mut v.norm.locations).into();
        }
    }

    let mut defs: BTreeMap<&Key, (&Option<String>, &'static str)> = BTreeMap::new();

    for v in versions.iter() {
        for (k, r) in &v.norm.rows {
            defs.entry(k).or_insert((&r.unit, r.typ));
        }
    }

    let targets: HashMap<&Key, &String> = versions.iter().flat_map(|v| &v.norm.targets).collect();
    let metrics: Vec<Value> = defs
        .iter()
        .map(|(k, (unit, typ))| {
            let (key, metric) = k;
            let (group, param) = split_key(key);

            json!({"key": key, "metric": metric, "unit": unit, "type": typ, "target": targets.get(k),
                   "group": group, "param": param, "better": better(&src.kind, metric, typ)})
        })
        .collect();

    let spread: HashSet<&Key> = versions.iter().flat_map(|v| v.norm.spread.keys()).collect();
    let chunk = |name: &str, idxs: &[usize]| -> std::io::Result<String> {
        let column = |get: &dyn Fn(&Version) -> Option<Value>| -> Value {
            idxs.iter().map(|&j| get(&versions[j]).unwrap_or(Value::Null)).collect()
        };
        let values: Vec<Value> =
            defs.keys().map(|m| column(&|v| v.norm.rows.get(*m).map(|r| r.value.clone()))).collect();
        let mut doc = json!({"versions": idxs, "values": values});
        if !spread.is_empty() {
            let s: Vec<Value> = defs
                .keys()
                .map(|m| if spread.contains(m) { column(&|v| v.norm.spread.get(*m).cloned()) } else { Value::Null })
                .collect();
            doc["spread"] = s.into();
        }

        put(out, &base, name, &doc)
    };

    let mut index_versions = Vec::new();

    for v in versions.iter() {
        let mut version = json!({
            "id": v.id, "commit": v.commit, "date": v.date, "cycle": v.cycle, "label": v.label,
            "release": v.release, "run": v.norm.run, "toolchain": v.norm.toolchain,
            "shard": put(out, &format!("{base}/v"), &v.id, &v.norm.shard)?,
        });
        if src.kind == "conformance" {
            version["measured"] = json!(v.norm.measured);
        }
        index_versions.push(version);
    }

    let idxs_of = |c: &str| -> Vec<usize> { (0..versions.len()).filter(|&i| versions[i].cycle == c).collect() };
    let mut released: Vec<&String> = versions.iter().map(|v| &v.cycle).filter(|c| *c != UNRELEASED).collect();
    released.sort_by(|a, b| (&tags[*a].date, a).cmp(&(&tags[*b].date, b)));
    released.dedup();
    let mut cycles = Vec::new();

    for c in released {
        let t = &tags[c];
        cycles
            .push(json!({"id": c, "tag": t.name, "date": t.date, "chunk": chunk(&format!("cycle-{c}"), &idxs_of(c))?}));
    }

    if versions.iter().any(|v| v.cycle == UNRELEASED) {
        let chunk = chunk(&format!("cycle-{UNRELEASED}"), &idxs_of(UNRELEASED))?;
        cycles.push(json!({"id": UNRELEASED, "tag": null, "date": null, "chunk": chunk}));
    }

    let rel: Vec<usize> = (0..versions.len()).filter(|&i| versions[i].release.is_some()).collect();
    let steps = steps.map(|s| put(out, &base, "steps", &json!({ "steps": s }))).transpose()?;

    let index = json!({
        "id": src.id, "kind": src.kind, "title": src.title, "repo": src.repo, "repo_url": src.repo_url,
        "branch": src.branch, "path": src.path, "matrix": src.matrix,
        "versions": index_versions, "cycles": cycles, "releases": chunk("releases", &rel)?, "metrics": metrics,
        "features": catalog.map(|c| &c.features), "roles": catalog.map(|c| &c.roles),
        "ledger": ledger, "steps": steps, "evidence": src.evidence,
    });

    put(out, &base, "index", &index)
}

/// Remove stale hashed files; only ever touches `<out>/sources`.
pub fn reset_out(out: &Path) -> std::io::Result<()> {
    let _ = std::fs::remove_dir_all(out.join("sources"));

    std::fs::create_dir_all(out)
}

/// The time `SOURCE_DATE_EPOCH` sets, for output that depends on the input only.
fn fixed_time() -> Option<chrono::DateTime<chrono::Utc>> {
    let epoch = std::env::var("SOURCE_DATE_EPOCH").ok()?.parse().ok()?;

    chrono::DateTime::from_timestamp(epoch, 0)
}

/// The GitHub Actions run this is, if it is one.
fn run_url() -> Option<String> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());

    Some(format!("{}/{}/actions/runs/{}", var("GITHUB_SERVER_URL")?, var("GITHUB_REPOSITORY")?, var("GITHUB_RUN_ID")?))
}

/// The newest report of each repository, newest first (DATA.md "`manifest.json`").
/// One declared more than once, as for releases of its own, goes by the name its
/// first source has. `ci` sources have runs, not reports.
fn newest_reports(out: &Path, entries: &[Value]) -> std::io::Result<Vec<Value>> {
    let mut newest: BTreeMap<String, Value> = BTreeMap::new();

    for e in entries.iter().filter(|e| e["status"] == "ok" && e["kind"] != "ci") {
        let index = summary::read_json(&out.join(e["index"].as_str().expect("an index path")))?;
        let Some(v) = index["versions"].as_array().and_then(|v| v.last()) else { continue };
        let url = index["repo_url"].as_str().expect("a repository's URL");
        let report = newest
            .entry(url.to_string())
            .or_insert_with(|| json!({"repo": e["repo"], "url": url, "commit": null, "published": null}));
        if report["published"].as_str() < v["date"].as_str() {
            report["commit"] = v["commit"].clone();
            report["published"] = v["date"].clone();
        }
    }

    let mut newest: Vec<Value> = newest.into_values().collect();
    newest.sort_by(|a, b| b["published"].as_str().cmp(&a["published"].as_str()));

    Ok(newest)
}

pub fn write_manifest(
    out: &Path,
    entries: &[Value],
    site: &Value,
    comparisons: &[Value],
    projects: &Value,
    matrices: &Value,
    components: &[Component],
) -> std::io::Result<()> {
    let components = components.iter().map(|c| write_component(out, entries, c)).collect::<Result<Vec<_>, _>>()?;
    let fixed = fixed_time();
    let manifest = json!({
        "format": super::FORMAT, "generated": super::iso(fixed.unwrap_or_else(chrono::Utc::now)),
        "run": if fixed.is_none() { run_url() } else { None },
        "reports": newest_reports(out, entries)?, "sources": entries,
        "summary": summary::write_summary(out, entries, comparisons)?, "site": site,
        "comparisons": comparisons, "projects": projects, "matrices": matrices,
        "components": components,
    });

    std::fs::write(out.join("manifest.json"), serde_json::to_vec(&manifest)?)
}

/// What a pattern of a component is matched against: the key, or a conformance key's subject name.
fn matched_part<'a>(kind: &str, key: &'a str) -> &'a str {
    if kind != "conformance" {
        return key;
    }

    let subject = key.split_once('/').map_or(key, |(s, _)| s);
    subject.split_once('[').map_or(subject, |(name, _)| name)
}

/// Write a component's members file (`sources/component-<id>.<hash>.json`): per
/// published source, its keys that a pattern matches. Returns its manifest entry.
fn write_component(out: &Path, entries: &[Value], c: &Component) -> std::io::Result<Value> {
    let mut members = Map::new();

    for (sid, pats) in &c.patterns {
        let Some(e) = entries.iter().find(|e| e["id"] == sid.as_str() && e["status"] == "ok") else { continue };
        let index = summary::read_json(&out.join(e["index"].as_str().expect("an index path")))?;
        let kind = index["kind"].as_str().unwrap_or("");
        let mut keys: Vec<&str> =
            index["metrics"].as_array().into_iter().flatten().filter_map(|m| m["key"].as_str()).collect();
        keys.dedup(); // sorted by key
        let mut used = vec![false; pats.len()];
        keys.retain(|k| {
            let part = matched_part(kind, k);
            let hits: Vec<usize> = (0..pats.len()).filter(|&i| pats[i].matches_with(part, super::GLOB)).collect();
            hits.iter().for_each(|&i| used[i] = true);

            !hits.is_empty()
        });

        for (p, _) in pats.iter().zip(&used).filter(|(_, u)| !**u) {
            warn(&format!("component {}: {sid}: {:?} matches nothing", c.id, p.as_str()));
        }

        if !keys.is_empty() {
            members.insert(sid.clone(), keys.into());
        }
    }

    let sources: Vec<&String> = c.patterns.keys().filter(|s| members.contains_key(*s)).collect();
    let file = put(out, "sources", &format!("component-{}", c.id), &json!({ "sources": members }))?;

    Ok(json!({"id": c.id, "title": c.title, "type": c.typ, "description": c.description, "project": c.project,
              "sources": sources, "members": file}))
}

pub fn manifest_entry(src: &Meta, index: Result<String, String>) -> Value {
    let mut e = json!({"id": src.id, "kind": src.kind, "title": src.title, "repo": src.repo, "matrix": src.matrix});
    match index {
        Ok(index) => (e["status"], e["index"]) = ("ok".into(), index.into()),
        Err(reason) => (e["status"], e["reason"]) = ("unpublished".into(), reason.into()),
    }

    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_keys() {
        assert_eq!(
            split_key("ffi/abi/enc/datagram@2/message/4096"),
            (Some("ffi/abi/enc/datagram@2/message"), Some(4096))
        );
        assert_eq!(split_key("a/b"), (Some("a"), None));
        assert_eq!(split_key("a/007"), (Some("a"), None));
        assert_eq!(split_key("a/0"), (Some("a"), Some(0)));
        assert_eq!(split_key("a"), (None, None));
    }
}
