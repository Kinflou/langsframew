//! The collector: reads report histories from git and writes the dataset
//! described in DATA.md.

pub mod catalog;
pub mod config;
pub mod git;
pub mod normalise;
pub mod publish;
pub mod summary;

use crate::py::{self, prefix};
use config::{Config, RepoCfg, Source, load_config, parse_toml};
use git::{Repo, Tag};
use indexmap::IndexMap;
use publish::{Meta, manifest_entry, publish_source, reset_out, write_manifest};
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const FORMAT: i64 = 1;
pub const KINDS: [&str; 7] = ["bench", "fuzz", "conformance", "size", "compile", "coverage", "ci"];
pub const UNRELEASED: &str = "unreleased";
const CI_EVENTS: [&str; 3] = ["push", "schedule", "workflow_dispatch"];
const CI_LIMIT: usize = 1000;

/// A source can't be published; the message becomes its `reason`.
#[derive(Debug)]
pub struct SourceError(pub String);

/// `sources.toml` is bad.
#[derive(Debug)]
pub struct ConfigError(pub String);

impl From<std::io::Error> for SourceError {
    fn from(e: std::io::Error) -> Self {
        SourceError(e.to_string())
    }
}

pub fn warn(msg: &str) {
    eprintln!("warning: {msg}");
}

/// Any ISO 8601 timestamp with an offset as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn utc(iso: &str) -> Option<String> {
    let d = chrono::DateTime::parse_from_rfc3339(iso).ok()?;
    Some(d.with_timezone(&chrono::Utc).format("%Y-%m-%dT%H:%M:%SZ").to_string())
}

/// `(key, metric)`.
pub type Key = (String, String);

#[derive(Clone, Debug)]
pub struct Row {
    pub value: Value,
    pub unit: Option<String>,
    pub typ: &'static str,
}

/// A version's report, normalised: `rows` maps `(key, metric)` to its value;
/// `shard` is the per-version file's content; `spread` maps `(key, metric)`
/// to the value's run-to-run spread, where reported.
#[derive(Clone, Debug)]
pub struct Norm {
    pub rows: IndexMap<Key, Row>,
    pub shard: Value,
    pub commit: Option<String>,
    pub toolchain: Option<String>,
    pub run: Value,
    pub spread: HashMap<Key, Value>,
}

impl Default for Norm {
    fn default() -> Self {
        Norm {
            rows: IndexMap::new(),
            shard: Value::Object(Map::new()),
            commit: None,
            toolchain: None,
            run: Value::Null,
            spread: HashMap::new(),
        }
    }
}

pub struct Version {
    pub id: String,
    pub commit: String,
    pub date: String,
    pub cycle: String,
    pub norm: Norm,
    pub label: String,
    pub release: Option<String>,
}

impl Version {
    pub fn new(id: String, commit: String, date: String, cycle: String, norm: Norm) -> Version {
        Version { id, commit, date, cycle, norm, label: String::new(), release: None }
    }
}

static GITHUB_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"github\.com[/:]([^/]+/[^/]+?)(?:\.git)?/?$").unwrap());

fn github_slug(url: &str) -> Result<String, SourceError> {
    GITHUB_RE.captures(url).map(|m| m[1].to_string()).ok_or_else(|| SourceError(format!("not a GitHub url: {url}")))
}

/// An HTTP GET for the GitHub API: the response's status and body, or why
/// there was none.
pub type Get = dyn Fn(&str, Option<&str>) -> Result<(u16, String), String>;

fn http_get(url: &str, token: Option<&str>) -> Result<(u16, String), String> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .new_agent();
    let mut req = agent
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "langsframew")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(t) = token {
        req = req.header("Authorization", &format!("Bearer {t}"));
    }
    let mut resp = req.call().map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    let body = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
    Ok((status, body))
}

/// The newest completed runs on `branch` for CI_EVENTS, at most CI_LIMIT, as
/// the API's objects.
pub fn fetch_runs(get: &Get, slug: &str, branch: &str, token: Option<&str>) -> Result<Vec<Value>, SourceError> {
    let mut runs: IndexMap<i64, Value> = IndexMap::new();
    for event in CI_EVENTS {
        for page in 1..=CI_LIMIT / 100 {
            let url = format!(
                "https://api.github.com/repos/{slug}/actions/runs?status=completed\
                 &branch={branch}&event={event}&per_page=100&page={page}"
            );
            let (status, body) =
                get(&url, token).map_err(|e| SourceError(format!("GitHub API unreachable for {slug}: {e}")))?;
            if !(200..300).contains(&status) {
                let hint = if status == 403 || status == 429 { " (rate limited; set GITHUB_TOKEN)" } else { "" };
                return Err(SourceError(format!("GitHub API {status} for {slug}{hint}")));
            }
            let doc: Value = serde_json::from_str(&body)
                .map_err(|e| SourceError(format!("GitHub API unreachable for {slug}: {e}")))?;
            let batch = doc.get("workflow_runs").and_then(Value::as_array).cloned().unwrap_or_default();
            for r in &batch {
                let Some(id) = r.get("id").and_then(Value::as_i64) else {
                    return Err(SourceError(format!("GitHub API gave a run without an `id` for {slug}")));
                };
                runs.insert(id, r.clone());
            }
            if batch.len() < 100 {
                break;
            }
        }
    }
    let mut newest: Vec<(i64, Value)> = runs.into_iter().collect();
    let created = |r: &Value| r.get("created_at").and_then(Value::as_str).unwrap_or("").to_string();
    newest.sort_by_key(|(id, r)| std::cmp::Reverse((created(r), *id)));
    newest.truncate(CI_LIMIT);
    Ok(newest.into_iter().map(|(_, r)| r).collect())
}

/// The runs a `ci` source reads, from its repository's URL.
pub type Runs = dyn Fn(&str, &str, Option<&str>) -> Result<Vec<Value>, SourceError>;

pub struct Collector<'a> {
    cfgs: &'a IndexMap<String, RepoCfg>,
    cache: PathBuf,
    locals: HashMap<String, PathBuf>,
    network: bool,
    runs: Box<Runs>,
    repos: HashMap<String, Repo>,
    failed: HashMap<String, String>,
}

impl<'a> Collector<'a> {
    pub fn new(
        cfgs: &'a IndexMap<String, RepoCfg>,
        cache: PathBuf,
        locals: HashMap<String, PathBuf>,
        network: bool,
    ) -> Self {
        let runs: Box<Runs> = Box::new(|url, branch, token| fetch_runs(&http_get, &github_slug(url)?, branch, token));
        Collector { cfgs, cache, locals, network, runs, repos: HashMap::new(), failed: HashMap::new() }
    }

    /// Read `ci` sources' runs with `runs` instead of the GitHub API.
    pub fn with_runs(mut self, runs: Box<Runs>) -> Self {
        self.runs = runs;
        self
    }

    fn repo(&mut self, name: &str) -> Result<&Repo, SourceError> {
        if let Some(reason) = self.failed.get(name) {
            return Err(SourceError(reason.clone()));
        }
        if !self.repos.contains_key(name) {
            let cfg = &self.cfgs[name];
            let repo = if let Some(path) = self.locals.get(name) {
                if !path.exists() {
                    let reason = format!("local checkout {} not found", path.display());
                    self.failed.insert(name.to_string(), reason.clone());
                    return Err(SourceError(reason));
                }
                Repo::new(cfg, path, false)
            } else {
                Repo::new(cfg, &self.cache.join(name), true)
            };
            self.repos.insert(name.to_string(), repo);
        }
        Ok(&self.repos[name])
    }

    fn features_for(&mut self, src: &Source, reports: &[Value]) -> Result<Map<String, Value>, SourceError> {
        if let Some(spec) = &src.features {
            let branch = self.cfgs[&spec.repo].default_branch.clone();
            let repo = self.repo(&spec.repo)?;
            let r = repo.ref_(&branch)?;
            let Some(raw) = repo.show(&r, &spec.path)? else {
                return Err(SourceError(format!("features file {} not found on {branch}", spec.path)));
            };
            let parsed = if spec.path.ends_with(".toml") {
                std::str::from_utf8(&raw)
                    .map_err(|e| e.to_string())
                    .and_then(parse_toml)
                    .and_then(|d| catalog::catalog_map(&d))
            } else {
                parse_json(&raw).and_then(|d| catalog::feature_map(&d))
            };
            return parsed.map_err(|e| SourceError(format!("features file doesn't parse: {e}")));
        }
        Ok(reports.last().and_then(|r| catalog::feature_map(r).ok()).unwrap_or_default())
    }

    /// The source's ledger (DATA.md), each entry with the index of the first
    /// version whose measured commit contains the pull request (or the
    /// commit); None when the source has no `ledger`.
    fn ledger_for(
        &mut self,
        src: &Source,
        versions: &[Version],
    ) -> Result<Option<Vec<Map<String, Value>>>, SourceError> {
        let Some(path) = &src.ledger else { return Ok(None) };
        let branch = self.cfgs[&src.repo].default_branch.clone();
        let repo = self.repo(&src.repo)?;
        let r = repo.ref_(&branch)?;
        let Some(raw) = repo.show(&r, path)? else {
            warn(&format!("{}: ledger {path} not found on {branch}", src.id));
            return Ok(Some(Vec::new()));
        };
        let norm = if src.kind == "bench" { catalog::normalise_ledger } else { catalog::normalise_acknowledged };
        let entries = std::str::from_utf8(&raw).map_err(|e| e.to_string()).and_then(parse_toml).and_then(|d| norm(&d));
        let mut entries = match entries {
            Ok(e) => e,
            Err(e) => {
                warn(&format!("{}: ledger doesn't parse: {e}", src.id));
                return Ok(Some(Vec::new()));
            }
        };
        let prs = repo.pr_commits(&r)?;
        for e in &mut entries {
            e.insert("version".into(), Value::Null);
            let merged = match (e["pr"].as_i64(), e.get("commit").and_then(Value::as_str)) {
                (Some(pr), _) => prs.get(&pr).cloned(),
                (None, Some(c)) => repo.resolve_commit(c)?,
                _ => None,
            };
            let Some(merged) = merged else { continue };
            for (i, v) in versions.iter().enumerate() {
                if repo.resolve_commit(&v.commit)?.is_some() && repo.contains(&merged, &v.commit)? {
                    e["version"] = Value::from(i);
                    break;
                }
            }
        }
        Ok(Some(entries))
    }

    fn meta(&self, src: &Source) -> Meta {
        Meta {
            id: src.id.clone(),
            kind: src.kind.clone(),
            title: src.title.clone(),
            repo: src.repo.clone(),
            repo_url: self.cfgs[&src.repo].url.as_str().into(),
            branch: src.branch.as_str().into(),
            path: py::opt(&src.path),
            matrix: src.matrix.clone(),
        }
    }

    fn collect_ci(&mut self, src: &Source, out: &Path) -> Result<String, SourceError> {
        if !self.network {
            return Err(SourceError("ci needs the network (--no-network)".into()));
        }
        let cfg = &self.cfgs[&src.repo];
        let (url, default_branch) = (cfg.url.clone(), cfg.default_branch.clone());
        let token = std::env::var("GITHUB_TOKEN").ok().filter(|t| !t.is_empty());
        let token = token.or_else(|| std::env::var("GH_TOKEN").ok().filter(|t| !t.is_empty()));
        let runs = (self.runs)(&url, &default_branch, token.as_deref())?;
        if runs.is_empty() {
            return Err(SourceError("no completed runs on the default branch".into()));
        }
        let repo = self.repo(&src.repo)?;
        repo.ref_(&default_branch)?; // fetches tags and the branch in a cache clone
        let has_tags = !repo.tags()?.is_empty();
        let (mut versions, mut missing) = (Vec::new(), 0);
        for r in runs.iter().rev() {
            // the API is newest first; walk oldest first
            let mut norm = normalise::run(r);
            let mut tag = None;
            match repo.resolve_commit(norm.commit.as_deref().unwrap_or(""))? {
                Some(full) => {
                    tag = if has_tags { repo.cycle_tag(&full)? } else { None };
                    norm.commit = Some(full);
                }
                None => missing += 1,
            }
            let started = Some(&r["run_started_at"]).filter(|x| py::truthy(x)).unwrap_or(&r["created_at"]);
            let date =
                started.as_str().and_then(utc).ok_or_else(|| SourceError("a run without a start time".into()))?;
            let commit = norm.commit.clone().unwrap_or_default();
            let cycle = tag.map_or(UNRELEASED.to_string(), |t| t.version);
            versions.push(Version::new(format!("run-{}", py::py_str(&r["id"])), commit, date, cycle, norm));
        }
        if missing > 0 {
            warn(&format!("{}: {missing} runs measured commits not in {}; counted as unreleased", src.id, src.repo));
        }
        versions.sort_by(|a, b| a.date.cmp(&b.date));
        let tags = tag_map(repo.tags()?);
        Ok(publish_source(out, &self.meta(src), &mut versions, &tags, None, None)?)
    }

    /// Publish one source; returns the index path.
    pub fn collect(&mut self, src: &Source, out: &Path) -> Result<String, SourceError> {
        if src.kind == "ci" {
            return self.collect_ci(src, out);
        }
        let path = src.path.as_deref().expect("a path on every source but ci");
        let repo = self.repo(&src.repo)?;
        let r = repo.ref_(&src.branch)?;
        let commits = repo.history(&r, path)?;
        if commits.is_empty() {
            return Err(SourceError(format!("path not found on branch {}", src.branch)));
        }
        let (mut versions, mut reports) = (Vec::new(), Vec::new());
        for (h, date) in commits {
            let Some(raw) = repo.show(&h, path)? else { continue }; // the commit deleted the file
            let parse = |raw: &[u8]| -> Result<(Value, Norm), String> {
                let rep = parse_json(raw)?;
                let norm = normalise::normaliser(&src.kind)(&rep)?;
                Ok((rep, norm))
            };
            let (rep, norm) =
                parse(&raw).map_err(|e| SourceError(format!("report at {} doesn't parse: {e}", prefix(&h, 10))))?;
            let mut measured = norm.commit.clone().unwrap_or_else(|| h.clone());
            let mut tag = None;
            match repo.resolve_commit(&measured)? {
                Some(full) => {
                    tag = repo.cycle_tag(&full)?;
                    measured = full;
                }
                None => warn(&format!(
                    "{}: measured commit {} (version {}) is not in {}; counted as unreleased",
                    src.id,
                    prefix(&measured, 12),
                    prefix(&h, 10),
                    src.repo
                )),
            }
            let cycle = tag.map_or(UNRELEASED.to_string(), |t| t.version);
            versions.push(Version::new(h, measured, date, cycle, norm));
            reports.push(rep);
        }
        if versions.is_empty() {
            return Err(SourceError(format!("path not found on branch {}", src.branch)));
        }
        let mut order: Vec<usize> = (0..versions.len()).collect();
        order.sort_by(|&a, &b| versions[a].date.cmp(&versions[b].date));
        let mut slots: Vec<Option<Version>> = versions.into_iter().map(Some).collect();
        let mut versions: Vec<Version> = order.iter().map(|&i| slots[i].take().expect("each once")).collect();
        let reports: Vec<Value> = order.iter().map(|&i| reports[i].clone()).collect();
        let features = if src.kind == "conformance" { Some(self.features_for(src, &reports)?) } else { None };
        let ledger =
            if src.kind == "bench" || src.kind == "conformance" { self.ledger_for(src, &versions)? } else { None };
        let tags = tag_map(self.repo(&src.repo)?.tags()?);
        Ok(publish_source(out, &self.meta(src), &mut versions, &tags, features.as_ref(), ledger.as_deref())?)
    }
}

/// A report's bytes as JSON (a UTF-8 byte order mark is allowed).
fn parse_json(raw: &[u8]) -> Result<Value, String> {
    let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
    serde_json::from_slice(raw).map_err(|e| e.to_string())
}

/// `{version: tag}`; of two tags with one version, the newer wins.
fn tag_map(tags: Vec<Tag>) -> HashMap<String, Tag> {
    tags.into_iter().map(|t| (t.version.clone(), t)).collect()
}

pub struct Options {
    pub sources: PathBuf,
    pub out: PathBuf,
    pub cache: PathBuf,
    pub locals: HashMap<String, PathBuf>,
    pub strict: bool,
    pub network: bool,
}

/// The exit status: 0, 1 with `strict` when a source is unpublished, 2 on a bad config.
pub fn run(opts: &Options, runs: Option<Box<Runs>>) -> i32 {
    match run_inner(opts, runs) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {}", e.0);
            2
        }
    }
}

fn run_inner(opts: &Options, runs: Option<Box<Runs>>) -> Result<i32, ConfigError> {
    let Config { project, matrices, repos, sources } = load_config(&opts.sources)?;
    let io = |e: std::io::Error| ConfigError(format!("{}: {e}", opts.out.display()));
    reset_out(&opts.out).map_err(io)?;
    let mut col = Collector::new(&repos, opts.cache.clone(), opts.locals.clone(), opts.network);
    if let Some(runs) = runs {
        col = col.with_runs(runs);
    }
    let (mut entries, mut bad) = (Vec::new(), 0);
    for src in &sources {
        let meta = col.meta(src);
        match col.collect(src, &opts.out) {
            Ok(index) => entries.push(manifest_entry(&meta, Ok(index))),
            Err(e) => {
                bad += 1;
                warn(&format!("{}: unpublished: {}", src.id, e.0));
                entries.push(manifest_entry(&meta, Err(e.0)));
            }
        }
    }
    write_manifest(&opts.out, &entries, &project, &matrices).map_err(io)?;
    Ok(if opts.strict && bad > 0 { 1 } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn fetch_runs_paginates_filters_and_caps() {
        let pages: Rc<RefCell<HashMap<String, Vec<usize>>>> = Rc::default();
        let seen = pages.clone();
        let get = move |url: &str, token: Option<&str>| -> Result<(u16, String), String> {
            assert_eq!(token, Some("tok"));
            let q = |k: &str| url.split(&format!("&{k}=")).nth(1).unwrap().split('&').next().unwrap().to_string();
            let (ev, page) = (q("event"), q("page").parse::<usize>().unwrap());
            seen.borrow_mut().entry(ev.clone()).or_default().push(page);
            let base = match ev.as_str() {
                "push" => 0,
                "schedule" => 10000,
                _ => 20000,
            };
            let n = match (ev.as_str(), page) {
                ("push", 1) => 100,
                ("push", 2) => 5,
                _ => 0,
            };
            let batch: Vec<Value> = (0..n)
                .map(|i| serde_json::json!({"id": base + i + 1000 * page, "created_at": format!("2026-01-01T00:{:02}:00Z", i % 60)}))
                .collect();
            Ok((200, serde_json::json!({"workflow_runs": batch}).to_string()))
        };
        let runs = fetch_runs(&get, "o/r", "main", Some("tok")).unwrap();
        assert_eq!(runs.len(), 105);
        assert_eq!(pages.borrow()["push"], vec![1, 2]);
        assert_eq!(pages.borrow()["schedule"], vec![1]);
    }

    #[test]
    fn utc_normalises_offsets() {
        assert_eq!(utc("2026-01-02T10:00:00+02:00").as_deref(), Some("2026-01-02T08:00:00Z"));
        assert_eq!(utc("2026-01-02T10:00:00Z").as_deref(), Some("2026-01-02T10:00:00Z"));
    }
}
