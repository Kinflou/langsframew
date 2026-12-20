//! `sources.yaml` or `sources.toml` (DATA.md "Inputs").

use super::{ConfigError, KINDS};
use indexmap::IndexMap;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::path::Path;
use std::sync::LazyLock;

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
    /// Source id → patterns over its keys (a conformance source's: its subjects' names).
    pub patterns: IndexMap<String, Vec<glob::Pattern>>,
}

pub struct Config {
    pub project: Value,
    pub matrices: Value,
    pub repos: IndexMap<String, RepoCfg>,
    pub sources: Vec<Source>,
    pub components: Vec<Component>,
}

/// A TOML value as the JSON value `tomllib` and `json.dumps` made of it.
fn toml_to_json(v: &toml::Value) -> Result<Value, String> {
    Ok(match v {
        toml::Value::String(s) => Value::String(s.clone()),
        toml::Value::Integer(i) => Value::from(*i),
        toml::Value::Float(f) => json!(f),
        toml::Value::Boolean(b) => Value::Bool(*b),
        toml::Value::Datetime(d) => return Err(format!("a date ({d}) where JSON can't hold one")),
        toml::Value::Array(a) => Value::Array(a.iter().map(toml_to_json).collect::<Result<_, _>>()?),
        toml::Value::Table(t) => Value::Object(
            t.iter().map(|(k, v)| Ok((k.clone(), toml_to_json(v)?))).collect::<Result<Map<_, _>, String>>()?,
        ),
    })
}

/// A TOML document, as JSON.
fn parse_toml(text: &str) -> Result<Value, String> {
    let t: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string().trim().to_string())?;
    toml_to_json(&toml::Value::Table(t))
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

/// A config file, as JSON: TOML when `path` ends `.toml`, else YAML.
pub fn parse_config(path: &str, text: &str) -> Result<Value, String> {
    if path.ends_with(".toml") { parse_toml(text) } else { parse_yaml(text) }
}

fn tables<'a>(doc: &'a Value, key: &str) -> Result<Vec<&'a Map<String, Value>>, ConfigError> {
    match doc.get(key) {
        None => Ok(Vec::new()),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| x.as_object().ok_or_else(|| ConfigError(format!("`{key}` is not a list of tables"))))
            .collect(),
        Some(_) => Err(ConfigError(format!("`{key}` is not a list of tables"))),
    }
}

fn string(t: &Map<String, Value>, k: &str, what: impl Fn() -> String) -> Result<String, ConfigError> {
    match t.get(k) {
        Some(Value::String(s)) => Ok(s.clone()),
        Some(_) => Err(ConfigError(format!("{}: `{k}` is a string", what()))),
        None => Err(ConfigError(format!("{}: missing `{k}`", what()))),
    }
}

fn file_ref(v: Option<&Value>, repos: &IndexMap<String, RepoCfg>) -> Option<Option<FileRef>> {
    match v {
        None => Some(None),
        Some(Value::Object(m)) => {
            match (m.get("repo").and_then(Value::as_str), m.get("path").and_then(Value::as_str)) {
                (Some(r), Some(p)) if repos.contains_key(r) => Some(Some(FileRef { repo: r.into(), path: p.into() })),
                _ => None,
            }
        }
        Some(_) => None,
    }
}

pub fn load_config(path: &Path) -> Result<Config, ConfigError> {
    let shown = path.display();
    let text = std::fs::read_to_string(path).map_err(|e| ConfigError(format!("{shown}: {e}")))?;
    let doc = parse_config(&path.to_string_lossy(), &text).map_err(|e| ConfigError(format!("{shown}: {e}")))?;

    let mut repos: IndexMap<String, RepoCfg> = IndexMap::new();
    for r in tables(&doc, "repo")? {
        let name_of = || r.get("name").map_or("?".to_string(), Value::to_string);
        for k in ["name", "url", "default_branch", "tag"] {
            if !r.contains_key(k) {
                return Err(ConfigError(format!("repo {}: missing `{k}`", name_of())));
            }
        }
        let what = || format!("repo {}", name_of());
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

    let mut matrices: Vec<Value> = Vec::new();
    let mut catalogs: IndexMap<String, Option<FileRef>> = IndexMap::new();
    for m in tables(&doc, "matrix")? {
        let id = match m.get("id") {
            Some(Value::String(s)) if ID_RE.is_match(s) => s.clone(),
            other => {
                return Err(ConfigError(format!("matrix id {other:?} must match [a-z0-9-]+")));
            }
        };
        if catalogs.contains_key(&id) {
            return Err(ConfigError(format!("duplicate matrix {id}")));
        }
        let description = m.get("description").cloned().unwrap_or(Value::Null);
        if !(description.is_null() || description.is_string()) {
            return Err(ConfigError(format!("matrix {id}: `description` is a string")));
        }
        let Some(catalog) = file_ref(m.get("catalog"), &repos) else {
            return Err(ConfigError(format!("matrix {id}: bad `catalog`")));
        };
        catalogs.insert(id.clone(), catalog);
        matrices.push(json!({"id": id, "description": description}));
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
        let id = match &s["id"] {
            Value::String(x) if ID_RE.is_match(x) => x.clone(),
            other => return Err(ConfigError(format!("source id {other} must match [a-z0-9-]+"))),
        };
        if sources.iter().any(|x| x.id == id) {
            return Err(ConfigError(format!("duplicate source id {id}")));
        }
        let kind = match s["kind"].as_str() {
            Some(k) if KINDS.contains(&k) => k.to_string(),
            _ => return Err(ConfigError(format!("source {id}: unknown kind {}", s["kind"]))),
        };
        let repo = match s["repo"].as_str() {
            Some(r) if repos.contains_key(r) => r.to_string(),
            _ => return Err(ConfigError(format!("source {id}: unknown repo {}", s["repo"]))),
        };
        let matrix = s.get("matrix").cloned().unwrap_or(Value::Null);
        if kind == "conformance" && !matrix.as_str().is_some_and(|m| catalogs.contains_key(m)) {
            return Err(ConfigError(format!("source {id}: `matrix` must name a declared matrix")));
        }
        let ledger = match s.get("ledger") {
            None => None,
            Some(Value::String(l)) if kind == "bench" || kind == "conformance" => Some(l.clone()),
            Some(_) => {
                return Err(ConfigError(format!(
                    "source {id}: `ledger` is a path, on bench and conformance sources only"
                )));
            }
        };
        let Some(mut features) = file_ref(s.get("features"), &repos) else {
            return Err(ConfigError(format!("source {id}: bad `features`")));
        };
        let what = || format!("source {id}");
        let (branch, path) = if ci {
            (repos[&repo].default_branch.clone(), None)
        } else {
            (string(s, "branch", what)?, Some(string(s, "path", what)?))
        };
        if kind == "conformance" && features.is_none() {
            features = catalogs[matrix.as_str().expect("checked above")].clone();
        }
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
        sources.push(Source { id, kind, title, repo, branch, path, matrix, ledger, features, evidence, locate });
    }
    // Evidence names sources of its kind, declared anywhere in the file.
    for s in &sources {
        for (kind, sid) in [("fuzz", &s.evidence.fuzz), ("bench", &s.evidence.bench)] {
            if let Some(sid) = sid.as_ref().filter(|sid| !sources.iter().any(|x| x.id == **sid && x.kind == kind)) {
                return Err(ConfigError(format!("source {}: `evidence.{kind}` names no {kind} source {sid}", s.id)));
            }
        }
    }
    let project = project_config(doc.get("project"), &sources)?;
    let components = tables(&doc, "component")?.into_iter().try_fold(Vec::new(), |mut out: Vec<Component>, c| {
        let c = component_config(c, &sources)?;
        if out.iter().any(|x| x.id == c.id) {
            return Err(ConfigError(format!("duplicate component {}", c.id)));
        }
        out.push(c);
        Ok(out)
    })?;
    Ok(Config { project, matrices: matrices.into(), repos, sources, components })
}

/// A `component` entry (DATA.md "Components").
fn component_config(c: &Map<String, Value>, sources: &[Source]) -> Result<Component, ConfigError> {
    let id = match c.get("id") {
        Some(Value::String(s)) if ID_RE.is_match(s) => s.clone(),
        other => return Err(ConfigError(format!("component id {other:?} must match [a-z0-9-]+"))),
    };
    let bad = |what: &str| ConfigError(format!("component {id}: {what}"));
    let title = match c.get("title") {
        None => Value::from(id.as_str()),
        Some(Value::String(t)) if !t.is_empty() => Value::from(t.as_str()),
        Some(_) => return Err(bad("`title` is a non-empty string")),
    };
    let typ = match c.get("type").and_then(Value::as_str) {
        Some(t @ ("binary" | "library")) => t.to_string(),
        _ => return Err(bad("`type` is binary or library")),
    };
    let description = c.get("description").cloned().unwrap_or(Value::Null);
    if !(description.is_null() || description.is_string()) {
        return Err(bad("`description` is a string"));
    }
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
    Ok(Component { id, title, typ, description, patterns })
}

/// `project`: the site's title, and the bench source the ratio page compares against.
fn project_config(p: Option<&Value>, sources: &[Source]) -> Result<Value, ConfigError> {
    let empty = Map::new();
    let p = match p {
        None => &empty,
        Some(Value::Object(m)) => m,
        Some(_) => return Err(ConfigError("project: `project` is a table".into())),
    };
    let title = match p.get("title") {
        None => Value::from("Observatory"),
        Some(Value::String(t)) if !t.is_empty() => Value::from(t.as_str()),
        Some(_) => return Err(ConfigError("project: `title` is a non-empty string".into())),
    };
    let baseline = match p.get("baseline") {
        None => Value::Null,
        Some(b) => {
            let src = b.get("source").and_then(|id| sources.iter().find(|s| *id == s.id.as_str()));
            let Some(src) = src.filter(|s| s.kind == "bench") else {
                return Err(ConfigError("project: `baseline.source` must name a bench source".into()));
            };
            let name = b.get("name").cloned().unwrap_or_else(|| src.title.clone());
            json!({"source": src.id, "name": name})
        }
    };
    Ok(json!({"title": title, "baseline": baseline}))
}
