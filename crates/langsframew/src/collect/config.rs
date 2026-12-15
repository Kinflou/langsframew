//! `sources.toml` (DATA.md "Inputs").

use super::{ConfigError, KINDS};
use crate::py::{obj, py_repr};
use indexmap::IndexMap;
use regex::Regex;
use serde_json::{Map, Value};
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
}

pub struct Config {
    pub project: Value,
    pub matrices: Value,
    pub repos: IndexMap<String, RepoCfg>,
    pub sources: Vec<Source>,
}

/// A TOML value as the JSON value `tomllib` and `json.dumps` made of it.
pub fn toml_to_json(v: &toml::Value) -> Result<Value, String> {
    Ok(match v {
        toml::Value::String(s) => Value::String(s.clone()),
        toml::Value::Integer(i) => Value::from(*i),
        toml::Value::Float(f) => crate::py::float_value(*f),
        toml::Value::Boolean(b) => Value::Bool(*b),
        toml::Value::Datetime(d) => return Err(format!("a date ({d}) where JSON can't hold one")),
        toml::Value::Array(a) => Value::Array(a.iter().map(toml_to_json).collect::<Result<_, _>>()?),
        toml::Value::Table(t) => Value::Object(
            t.iter().map(|(k, v)| Ok((k.clone(), toml_to_json(v)?))).collect::<Result<Map<_, _>, String>>()?,
        ),
    })
}

/// A TOML document, as JSON.
pub fn parse_toml(text: &str) -> Result<Value, String> {
    let t: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string().trim().to_string())?;
    toml_to_json(&toml::Value::Table(t))
}

fn tables<'a>(doc: &'a Value, key: &str) -> Result<Vec<&'a Map<String, Value>>, ConfigError> {
    match doc.get(key) {
        None => Ok(Vec::new()),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| x.as_object().ok_or_else(|| ConfigError(format!("`{key}` is not an array of tables"))))
            .collect(),
        Some(_) => Err(ConfigError(format!("`{key}` is not an array of tables"))),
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
    let doc = parse_toml(&text).map_err(|e| ConfigError(format!("{shown}: {e}")))?;

    let mut repos: IndexMap<String, RepoCfg> = IndexMap::new();
    for r in tables(&doc, "repo")? {
        let name_of = || r.get("name").map_or("?".to_string(), crate::py::py_str);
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
                let shown = other.map_or("None".to_string(), py_repr);
                return Err(ConfigError(format!("matrix id {shown} must match [a-z0-9-]+")));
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
        matrices.push(obj([("id", id.into()), ("description", description)]));
    }

    let mut sources: Vec<Source> = Vec::new();
    for s in tables(&doc, "source")? {
        let ci = s.get("kind").and_then(Value::as_str) == Some("ci");
        let need: &[&str] =
            if ci { &["id", "kind", "title", "repo"] } else { &["id", "kind", "title", "repo", "branch", "path"] };
        let id_of = || s.get("id").map_or("?".to_string(), crate::py::py_str);
        for k in need {
            if !s.contains_key(*k) {
                return Err(ConfigError(format!("source {}: missing `{k}`", id_of())));
            }
        }
        let id = match &s["id"] {
            Value::String(x) if ID_RE.is_match(x) => x.clone(),
            other => return Err(ConfigError(format!("source id {} must match [a-z0-9-]+", py_repr(other)))),
        };
        if sources.iter().any(|x| x.id == id) {
            return Err(ConfigError(format!("duplicate source id {id}")));
        }
        let kind = match s["kind"].as_str() {
            Some(k) if KINDS.contains(&k) => k.to_string(),
            _ => return Err(ConfigError(format!("source {id}: unknown kind {}", py_repr(&s["kind"])))),
        };
        let repo = match s["repo"].as_str() {
            Some(r) if repos.contains_key(r) => r.to_string(),
            _ => return Err(ConfigError(format!("source {id}: unknown repo {}", py_repr(&s["repo"])))),
        };
        let matrix = s.get("matrix").cloned().unwrap_or(Value::Null);
        if kind == "conformance" && !matrix.as_str().is_some_and(|m| catalogs.contains_key(m)) {
            return Err(ConfigError(format!("source {id}: `matrix` must name a declared [[matrix]]")));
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
        sources.push(Source { id, kind, title: s["title"].clone(), repo, branch, path, matrix, ledger, features });
    }
    let project = project_config(doc.get("project"), &sources)?;
    Ok(Config { project, matrices: matrices.into(), repos, sources })
}

/// `[project]`: the site's title, and the bench source the ratio page compares against.
fn project_config(p: Option<&Value>, sources: &[Source]) -> Result<Value, ConfigError> {
    let empty = Map::new();
    let p = match p {
        None => &empty,
        Some(Value::Object(m)) => m,
        Some(_) => return Err(ConfigError("project: `[project]` is a table".into())),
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
            obj([("source", src.id.as_str().into()), ("name", name)])
        }
    };
    Ok(obj([("title", title), ("baseline", baseline)]))
}
