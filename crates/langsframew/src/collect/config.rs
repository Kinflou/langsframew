//! `sources.yaml` (DATA.md "Inputs").
//
use std::path::Path;
use std::sync::LazyLock;

//
use super::{ConfigError, KINDS};

//
use indexmap::IndexMap;
use regex::Regex;
use serde_json::{Map, Value, json};

static ID_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9-]+$").unwrap());

pub struct RepoCfg {
    pub name: String,
    pub url: String,
    pub default_branch: String,
    pub tag_re: Regex,
}

/// A file in a repository, at its default branch's tip.
#[derive(Clone)]
pub struct FileRef {
    pub repo: String,
    pub path: String,
}

pub struct Source {
    pub id: String,
    pub kind: String,
    pub title: Value,
    pub repo: String,

    /// The repository's default branch for a `ci` source.
    pub branch: String,

    /// None for a `ci` source.
    pub path: Option<String>,
    pub matrix: Value,

    /// Conformance: its matrix's project, which its catalog must name.
    pub project: Option<String>,
    pub ledger: Option<String>,
    pub features: Option<FileRef>,

    /// Conformance: the sources its claims' `fuzzed_by` and `benched_by` keys are in.
    pub evidence: Evidence,

    /// Where a key's file is, when the report doesn't say (DATA.md "Locations").
    pub locate: Option<Locate>,
}

/// A `locate` template: `path` with `{key}` replaced by the key, in `repo`.
pub struct Locate {
    pub repo: String,
    pub path: String,
}

/// A conformance source's `evidence` (DATA.md "Evidence"): source ids.
#[derive(Default)]
pub struct Evidence {
    pub fuzz: Option<String>,
    pub bench: Option<String>,
}

/// A binary or library, and what of the sources' rows is its.
pub struct Component {
    pub id: String,
    pub title: Value,
    /// `binary` or `library`.
    pub typ: String,
    pub description: Value,
    /// The declared project it is part of, or null.
    pub project: Value,
    /// Source id → patterns over its keys (a conformance source's: its subjects' names).
    pub patterns: IndexMap<String, Vec<glob::Pattern>>,
}

pub struct Config {
    pub site: Value,
    /// One entry per comparison (DATA.md "Comparisons").
    pub comparisons: Vec<Value>,
    pub projects: Value,
    pub matrices: Value,
    pub repos: IndexMap<String, RepoCfg>,
    pub sources: Vec<Source>,
    pub components: Vec<Component>,
}

/// A YAML value as JSON: string keys, no tags, finite numbers.
fn yaml_to_json(v: &serde_norway::Value) -> Result<Value, String> {
    use serde_norway::Value as Y;

    Ok(match v {
        Y::Null => Value::Null,
        Y::Bool(b) => Value::Bool(*b),
        Y::Number(n) => match (n.as_i64(), n.as_u64(), n.as_f64()) {
            (Some(i), _, _) => Value::from(i),
            (_, Some(u), _) => Value::from(u),
            (_, _, f) => {
                f.and_then(serde_json::Number::from_f64).ok_or(format!("{n} where JSON can't hold it"))?.into()
            }
        },
        Y::String(s) => Value::String(s.clone()),
        Y::Sequence(a) => Value::Array(a.iter().map(yaml_to_json).collect::<Result<_, _>>()?),
        Y::Mapping(m) => Value::Object(
            m.iter()
                .map(|(k, v)| match k {
                    Y::String(k) => Ok((k.clone(), yaml_to_json(v)?)),
                    _ => Err(format!(
                        "a key ({}) that isn't a string",
                        serde_norway::to_string(k).unwrap_or_default().trim()
                    )),
                })
                .collect::<Result<Map<_, _>, String>>()?,
        ),
        Y::Tagged(t) => return Err(format!("a tagged value ({})", t.tag)),
    })
}

/// A YAML document, as JSON; an empty one is an empty mapping.
fn parse_yaml(text: &str) -> Result<Value, String> {
    let mut y: serde_norway::Value = serde_norway::from_str(text).map_err(|e| e.to_string())?;
    y.apply_merge().map_err(|e| e.to_string())?;
    match yaml_to_json(&y)? {
        Value::Null => Ok(Value::Object(Map::new())),
        v @ Value::Object(_) => Ok(v),
        _ => Err("the document is not a mapping".into()),
    }
}

/// A config file, YAML or JSON, as JSON.
pub fn parse_config(path: &str, text: &str) -> Result<Value, String> {
    if path.ends_with(".toml") {
        return Err("TOML isn't read: write it as YAML, with the same keys".into());
    }
    parse_yaml(text)
}

/// `key`: the list of tables, none when absent.
pub(crate) fn tables<'a>(doc: &'a Value, key: &str) -> crate::Result<Vec<&'a Map<String, Value>>> {
    let bad = || format!("`{key}` is not a list of tables");
    match doc.get(key) {
        None => Ok(Vec::new()),
        Some(Value::Array(a)) => a.iter().map(|x| x.as_object().ok_or_else(bad)).collect(),
        Some(_) => Err(bad()),
    }
}

fn string(t: &Map<String, Value>, k: &str, what: impl Fn() -> String) -> Result<String, ConfigError> {
    match t.get(k) {
        Some(Value::String(s)) => Ok(s.clone()),
        Some(_) => Err(ConfigError(format!("{}: `{k}` is a string", what()))),
        None => Err(ConfigError(format!("{}: missing `{k}`", what()))),
    }
}

/// A table's `id`: `[a-z0-9-]+`, and not `taken`.
fn id(t: &Map<String, Value>, what: &str, taken: impl Fn(&str) -> bool) -> Result<String, ConfigError> {
    let id = match t.get("id") {
        Some(Value::String(s)) if ID_RE.is_match(s) => s.clone(),
        other => return Err(ConfigError(format!("{what} id {other:?} must match [a-z0-9-]+"))),
    };
    if taken(&id) {
        return Err(ConfigError(format!("duplicate {what} {id}")));
    }
    Ok(id)
}

/// A table's `title`: a non-empty string, else `default`.
fn title(t: &Map<String, Value>, default: &str) -> crate::Result<Value> {
    match t.get("title") {
        None => Ok(default.into()),
        Some(Value::String(s)) if !s.is_empty() => Ok(s.as_str().into()),
        Some(_) => Err("`title` is a non-empty string".into()),
    }
}

/// A table's `description`: a string, else null.
fn description(t: &Map<String, Value>) -> crate::Result<Value> {
    match t.get("description") {
        None => Ok(Value::Null),
        Some(d @ (Value::Null | Value::String(_))) => Ok(d.clone()),
        Some(_) => Err("`description` is a string".into()),
    }
}

pub fn load_config(path: &Path) -> Result<Config, ConfigError> {
    let shown = path.display();
    let text = std::fs::read_to_string(path).map_err(|e| ConfigError(format!("{shown}: {e}")))?;
    let doc = parse_config(&path.to_string_lossy(), &text).map_err(|e| ConfigError(format!("{shown}: {e}")))?;

    let mut repos: IndexMap<String, RepoCfg> = IndexMap::new();
    for r in tables(&doc, "repo")? {
        let what = || format!("repo {}", r.get("name").map_or("?".to_string(), Value::to_string));
        let name = string(r, "name", what)?;
        let tag = string(r, "tag", what)?;
        let tag_re = Regex::new(&tag).map_err(|e| ConfigError(format!("repo {name}: bad tag regex: {e}")))?;
        if !tag_re.capture_names().any(|n| n == Some("version")) {
            return Err(ConfigError(format!("repo {name}: tag regex needs a `version` group")));
        }
        if repos.contains_key(&name) {
            return Err(ConfigError(format!("duplicate repo {name}")));
        }
        let cfg = RepoCfg {
            url: string(r, "url", what)?,
            default_branch: string(r, "default_branch", what)?,
            name: name.clone(),
            tag_re,
        };
        repos.insert(name, cfg);
    }

    if doc.get("project").is_some_and(Value::is_object) {
        return Err(ConfigError("`project` is a list of projects; the site's title is under `site`".into()));
    }

    let mut projects: Vec<Value> = Vec::new();

    // Project id → its repo and catalog.
    let mut declared: IndexMap<String, (String, Option<FileRef>)> = IndexMap::new();

    for p in tables(&doc, "project")? {
        let id = id(p, "project", |id| declared.contains_key(id))?;
        let bad = |what: &str| ConfigError(format!("project {id}: {what}"));
        let title = title(p, &id).map_err(|e| bad(&e))?;
        let description = description(p).map_err(|e| bad(&e))?;
        let repo = match p.get("repo").and_then(Value::as_str) {
            Some(r) if repos.contains_key(r) => r.to_string(),
            _ => return Err(bad("`repo` must name a declared repo")),
        };
        let catalog = match p.get("catalog") {
            None => None,
            Some(Value::String(c)) if !c.is_empty() => Some(FileRef { repo: repo.clone(), path: c.clone() }),
            Some(_) => return Err(bad("`catalog` is a path")),
        };
        projects.push(json!({"id": id, "title": title, "description": description, "repo": repo}));
        declared.insert(id, (repo, catalog));
    }

    let mut matrices: Vec<Value> = Vec::new();

    // Matrix id → its project.
    let mut matrix_projects: IndexMap<String, String> = IndexMap::new();

    for m in tables(&doc, "matrix")? {
        let id = id(m, "matrix", |id| matrix_projects.contains_key(id))?;
        let description = description(m).map_err(|e| ConfigError(format!("matrix {id}: {e}")))?;
        let project = match m.get("project").and_then(Value::as_str) {
            Some(p) if declared.contains_key(p) => p.to_string(),
            _ => return Err(ConfigError(format!("matrix {id}: `project` must name a declared project"))),
        };

        matrices.push(json!({"id": id, "description": description, "project": project}));
        matrix_projects.insert(id, project);
    }

    let mut sources: Vec<Source> = Vec::new();

    for s in tables(&doc, "source")? {
        let ci = s.get("kind").and_then(Value::as_str) == Some("ci");
        let need: &[&str] =
            if ci { &["id", "kind", "title", "repo"] } else { &["id", "kind", "title", "repo", "branch", "path"] };

        let id_of = || s.get("id").map_or("?".to_string(), Value::to_string);
        for k in need {
            if !s.contains_key(*k) {
                return Err(ConfigError(format!("source {}: missing `{k}`", id_of())));
            }
        }

        let id = id(s, "source", |id| sources.iter().any(|x| x.id == id))?;
        let kind = match s["kind"].as_str() {
            Some(k) if KINDS.contains(&k) => k.to_string(),
            _ => return Err(ConfigError(format!("source {id}: unknown kind {}", s["kind"]))),
        };

        let repo = match s["repo"].as_str() {
            Some(r) if repos.contains_key(r) => r.to_string(),
            _ => return Err(ConfigError(format!("source {id}: unknown repo {}", s["repo"]))),
        };

        let matrix = s.get("matrix").cloned().unwrap_or(Value::Null);
        let project = match (kind.as_str(), matrix.as_str().and_then(|m| matrix_projects.get(m))) {
            ("conformance", None) => {
                return Err(ConfigError(format!("source {id}: `matrix` must name a declared matrix")));
            }
            (_, project) => project.cloned(),
        };

        let ledger = match s.get("ledger") {
            None => None,
            Some(Value::String(l)) if kind == "bench" || kind == "conformance" => Some(l.clone()),
            Some(_) => {
                return Err(ConfigError(format!(
                    "source {id}: `ledger` is a path, on bench and conformance sources only"
                )));
            }
        };

        // Its own catalog, in its project's repo, or else the project's.
        let features = match (s.get("features"), &project) {
            (None, Some(p)) if kind == "conformance" => declared[p].1.clone(),
            (None, _) => None,
            (Some(Value::String(f)), Some(p)) if !f.is_empty() && kind == "conformance" => {
                Some(FileRef { repo: declared[p].0.clone(), path: f.clone() })
            }
            (Some(_), _) => {
                return Err(ConfigError(format!(
                    "source {id}: `features` is a path in its project's repo, on conformance sources only"
                )));
            }
        };

        let what = || format!("source {id}");
        let (branch, path) = if ci {
            (repos[&repo].default_branch.clone(), None)
        } else {
            (string(s, "branch", what)?, Some(string(s, "path", what)?))
        };

        let evidence = match s.get("evidence") {
            None => Evidence::default(),
            Some(Value::Object(e)) if kind == "conformance" && e.keys().all(|k| k == "fuzz" || k == "bench") => {
                let named = |k: &str| e.get(k).map(|v| v.as_str().map(str::to_string).ok_or(()));
                match (named("fuzz").transpose(), named("bench").transpose()) {
                    (Ok(fuzz), Ok(bench)) => Evidence { fuzz, bench },
                    _ => return Err(ConfigError(format!("source {id}: `evidence` names source ids"))),
                }
            }
            Some(_) => {
                return Err(ConfigError(format!(
                    "source {id}: `evidence` is a table of `fuzz` and `bench`, on conformance sources only"
                )));
            }
        };

        let locate = match s.get("locate") {
            None => None,
            Some(Value::Object(l)) if !ci && l.keys().all(|k| k == "path" || k == "repo") => {
                let at = l.get("repo").map_or(Some(repo.as_str()), Value::as_str).filter(|r| repos.contains_key(*r));
                match (at, l.get("path").and_then(Value::as_str).filter(|p| !p.is_empty())) {
                    (Some(r), Some(p)) => Some(Locate { repo: r.to_string(), path: p.to_string() }),
                    _ => {
                        return Err(ConfigError(format!(
                            "source {id}: `locate` needs a `path`, and any `repo` declared"
                        )));
                    }
                }
            }
            Some(_) => {
                return Err(ConfigError(format!("source {id}: `locate` is a table of `path` and `repo`, not on ci")));
            }
        };

        let title = s["title"].clone();
        sources.push(Source {
            id,
            kind,
            title,
            repo,
            branch,
            path,
            matrix,
            project,
            ledger,
            features,
            evidence,
            locate,
        });
    }

    // Evidence names sources of its kind, declared anywhere in the file.
    for s in &sources {
        for (kind, sid) in [("fuzz", &s.evidence.fuzz), ("bench", &s.evidence.bench)] {
            if let Some(sid) = sid.as_ref().filter(|sid| !sources.iter().any(|x| x.id == **sid && x.kind == kind)) {
                return Err(ConfigError(format!("source {}: `evidence.{kind}` names no {kind} source {sid}", s.id)));
            }
        }
    }

    let site = site_config(doc.get("site"))?;
    let comparisons = comparisons(&doc, &sources)?;
    let mut components: Vec<Component> = Vec::new();

    for c in tables(&doc, "component")? {
        components.push(component_config(c, &sources, &declared, &components)?);
    }

    Ok(Config { site, comparisons, projects: projects.into(), matrices: matrices.into(), repos, sources, components })
}

/// A `component` entry (DATA.md "Components").
fn component_config<T>(
    c: &Map<String, Value>,
    sources: &[Source],
    projects: &IndexMap<String, T>,
    components: &[Component],
) -> Result<Component, ConfigError> {
    let id = id(c, "component", |id| components.iter().any(|x| x.id == id))?;
    let bad = |what: &str| ConfigError(format!("component {id}: {what}"));
    let title = title(c, &id).map_err(|e| bad(&e))?;
    let typ = match c.get("type").and_then(Value::as_str) {
        Some(t @ ("binary" | "library")) => t.to_string(),
        _ => return Err(bad("`type` is binary or library")),
    };
    let description = description(c).map_err(|e| bad(&e))?;
    let project = match c.get("project") {
        None => Value::Null,
        Some(Value::String(p)) if projects.contains_key(p) => Value::from(p.as_str()),
        Some(_) => return Err(bad("`project` must name a declared project")),
    };
    let Some(Value::Object(m)) = c.get("match") else {
        return Err(bad("`match` is a table of source ids to lists of patterns"));
    };

    let mut patterns = IndexMap::new();

    for (sid, pats) in m {
        if !sources.iter().any(|s| s.id == *sid) {
            return Err(bad(&format!("`match` names no source {sid}")));
        }
        let pats = pats
            .as_array()
            .filter(|a| !a.is_empty())
            .ok_or_else(|| bad(&format!("`match.{sid}` is a non-empty list of patterns")))?
            .iter()
            .map(|p| {
                let p = p.as_str().ok_or_else(|| bad(&format!("`match.{sid}` is a list of strings")))?;
                glob::Pattern::new(p).map_err(|e| bad(&format!("`match.{sid}`: bad pattern {p:?}: {e}")))
            })
            .collect::<Result<_, _>>()?;
        patterns.insert(sid.clone(), pats);
    }

    Ok(Component { id, title, typ, description, project, patterns })
}

/// `site`: the site's title.
fn site_config(p: Option<&Value>) -> Result<Value, ConfigError> {
    let empty = Map::new();
    let p = match p {
        None => &empty,
        Some(Value::Object(m)) => m,
        Some(_) => return Err(ConfigError("site: `site` is a table".into())),
    };
    if p.contains_key("baseline") {
        return Err(ConfigError("site: `baseline` is gone: declare each comparison under `comparison`".into()));
    }
    let title = title(p, "Observatory").map_err(|e| ConfigError(format!("site: {e}")))?;

    Ok(json!({"title": title}))
}

/// The kinds whose sources can be compared.
pub(super) const COMPARED: [&str; 3] = ["bench", "size", "compile"];

/// Whether a side's `keys` says what to match a key by: it has wildcards, at most one `*` to a `/`
/// segment, and at most one `**`, a segment of its own.
fn keys_pattern(keys: &str) -> bool {
    let wide = keys.split('/').filter(|p| *p == "**").count();

    keys.contains('*') && wide <= 1 && keys.split('/').all(|p| p == "**" || p.matches('*').count() <= 1)
}

/// What a side's `keys` leaves of a key, which the sides are matched by: what its wildcards stand
/// for, joined by `/`. `*` is within a segment, `**` one or more whole ones. `None` when the key
/// isn't the side's. Without a pattern, every key, whole.
pub(super) fn work(keys: Option<&str>) -> impl Fn(&str) -> Option<String> {
    let re = keys.map(|k| {
        let re = regex::escape(k).replace(r"\*\*", "(.*)").replace(r"\*", "([^/]+)");
        Regex::new(&format!("^{re}$")).expect("an escaped pattern")
    });

    move |key: &str| {
        let Some(re) = &re else { return Some(key.to_string()) };
        let parts: Vec<&str> = re.captures(key)?.iter().skip(1).flatten().map(|m| m.as_str()).collect();

        Some(parts.join("/"))
    }
}

/// One side of a comparison: a bench, size or compile source, what to call it, its metric, and which of its
/// keys. With the source's kind, which every side shares.
fn side(t: &Map<String, Value>, sources: &[Source], what: &str) -> Result<(Value, String), ConfigError> {
    let bad = |e: &str| ConfigError(format!("{what}: {e}"));
    let src = t.get("source").and_then(|id| sources.iter().find(|s| *id == s.id.as_str()));
    let src = src
        .filter(|s| COMPARED.contains(&s.kind.as_str()))
        .ok_or_else(|| bad("`source` must name a bench, size or compile source"))?;
    let metric = match src.kind.as_str() {
        "size" => "bytes",
        // The runner `report-rust-compile` records unless told another.
        "compile" => "seconds@github-hosted",
        _ => "instructions",
    };
    let text = |k: &str, default: Value| match t.get(k) {
        None => Ok(default),
        Some(Value::String(s)) if !s.is_empty() => Ok(s.as_str().into()),
        Some(_) => Err(bad(&format!("`{k}` is a non-empty string"))),
    };

    let keys = text("keys", Value::Null)?;
    if keys.as_str().is_some_and(|k| !keys_pattern(k)) {
        return Err(bad(&format!(
            "`keys` {keys} needs wildcards: at most one `*` to a segment, and one `**`, a segment of its own"
        )));
    }

    let side = json!({"source": src.id, "name": text("name", src.title.clone())?,
                      "metric": text("metric", metric.into())?, "keys": keys});

    Ok((side, src.kind.clone()))
}

/// `comparison` (DATA.md "Comparisons"), in the file's order.
fn comparisons(doc: &Value, sources: &[Source]) -> Result<Vec<Value>, ConfigError> {
    let mut out: Vec<Value> = Vec::new();

    for c in tables(doc, "comparison")? {
        let id = id(c, "comparison", |id| out.iter().any(|x| x["id"] == id))?;
        let what = format!("comparison {id}");
        let bad = |e: &str| ConfigError(format!("{what}: {e}"));
        let title = match c.get("title") {
            Some(Value::String(t)) if !t.is_empty() => t,
            _ => return Err(bad("`title` is a non-empty string")),
        };
        let note = match c.get("note") {
            None => Value::Null,
            Some(n @ (Value::Null | Value::String(_))) => n.clone(),
            Some(_) => return Err(bad("`note` is a string")),
        };
        let against = c.get("against").and_then(Value::as_object).ok_or_else(|| bad("`against` is a table"))?;
        let list = c.get("sources").and_then(Value::as_array).filter(|a| !a.is_empty());
        let list = list
            .and_then(|a| a.iter().map(Value::as_object).collect::<Option<Vec<_>>>())
            .ok_or_else(|| bad("`sources` is a non-empty list of tables"))?;
        let mut sides: Vec<Value> = Vec::new();
        let mut kinds: Vec<String> = Vec::new();

        for s in std::iter::once(against).chain(list) {
            let (s, kind) = side(s, sources, &what)?;

            if kinds.first().is_some_and(|k| *k != kind) {
                return Err(bad("its sides are all of one kind: bench, size or compile sources"));
            }
            if sides.iter().any(|x| x["name"] == s["name"]) {
                return Err(bad(&format!("two sides are called {}: give each its own `name`", s["name"])));
            }
            if sides.iter().any(|x| ["source", "metric", "keys"].iter().all(|k| x[*k] == s[*k])) {
                return Err(bad(&format!("{} is the same benchmarks as another side", s["name"])));
            }

            sides.push(s);
            kinds.push(kind);
        }

        let against = sides.remove(0);
        out.push(
            json!({"id": id, "kind": kinds[0], "title": title, "note": note, "against": against, "sources": sides}),
        );
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_side_is_matched_by() {
        for (keys, key, is) in [
            (None, "rpc/answer/16", Some("rpc/answer/16")),
            (Some("ffi/abi/**"), "ffi/abi/feed/16", Some("feed/16")),
            (Some("ffi/abi/**"), "ffi/abi/hash", Some("hash")),
            (Some("ffi/abi/**"), "ffi/core/feed/16", None),
            (Some("ffi/abi/**"), "ffi/abi", None), // `**` is one segment or more
            (Some("format/**/json"), "format/encode/nested/json", Some("encode/nested")),
            (Some("format/**/json"), "format/json", None),
            (Some("format/**/json"), "format/encode/nested/packed", None),
            // Several wildcards.
            (Some("envelope/*/jsonrpc/*"), "envelope/encode/jsonrpc/16", Some("encode/16")),
            (Some("envelope/*/jsonrpc/*"), "envelope/encode/call/16", None),
            (Some("envelope/*/jsonrpc/*"), "envelope/encode/jsonrpc/16/warm", None), // `*` is within a segment
            (Some("*/abi/**"), "ffi/abi/feed/16", Some("ffi/feed/16")),
            // Part of a segment.
            (Some("suite*/b/x-*-y"), "suite12/b/x-7-y", Some("12/7")),
            (Some("suite*/b/x-*-y"), "suite12/b/x--y", None),
            (Some("aba*aba"), "ababa", None),
        ] {
            assert_eq!(work(keys)(key).as_deref(), is, "{keys:?} on {key}");
        }
    }

    #[test]
    fn keys_patterns() {
        for keys in ["ffi/abi/**", "**/json", "envelope/*/jsonrpc/*", "*/abi/**", "suite*/x-*-y"] {
            assert!(keys_pattern(keys), "{keys}");
        }
        for keys in ["ffi/abi", "**/abi/**", "ffi**", "ffi/***", "ffi/*-*"] {
            assert!(!keys_pattern(keys), "{keys}");
        }
    }
}
