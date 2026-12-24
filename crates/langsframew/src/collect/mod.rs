//! The collector: reads report histories from git and writes the dataset
//! described in DATA.md.

pub(crate) mod catalog;
pub mod config;
pub(crate) mod git;
mod github;
pub(crate) mod locate;
pub mod normalise;
pub(crate) mod publish;
pub(crate) mod steps;
pub(crate) mod summary;
pub(crate) mod verdicts;

//
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

//
use catalog::Catalog;
use config::{Config, RepoCfg, Source, load_config, parse_config};
use git::{Repo, Tag};
use publish::{Meta, manifest_entry, publish_source, reset_out, write_manifest};

//
use indexmap::IndexMap;
use serde_json::{Map, Value, json};

pub const FORMAT: i64 = 11;
pub const KINDS: [&str; 7] = ["bench", "fuzz", "conformance", "size", "compile", "coverage", "ci"];
pub const UNRELEASED: &str = "unreleased";

/// A source can't be published; the message becomes its `reason`.
#[derive(Debug)]
pub struct SourceError(pub String);

/// The sources file is bad.
#[derive(Debug)]
pub struct ConfigError(pub String);

impl From<String> for ConfigError {
    fn from(e: String) -> Self {
        ConfigError(e)
    }
}

impl From<std::io::Error> for SourceError {
    fn from(e: std::io::Error) -> Self {
        SourceError(e.to_string())
    }
}

pub fn warn(msg: &str) {
    eprintln!("warning: {msg}");
}

/// A time as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn iso(t: chrono::DateTime<chrono::Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// An ISO 8601 timestamp with an offset as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn utc(iso_8601: &str) -> Option<String> {
    Some(iso(chrono::DateTime::parse_from_rfc3339(iso_8601).ok()?.to_utc()))
}

/// Glob matching for keys and test ids: `*` and `?` stay within a `/`
/// segment, `**` crosses them.
pub(crate) const GLOB: glob::MatchOptions =
    glob::MatchOptions { case_sensitive: true, require_literal_separator: true, require_literal_leading_dot: false };

/// `s`'s first `n` characters.
pub fn prefix(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

/// `(key, metric)`.
pub type Key = (String, String);

pub(crate) fn key(a: impl Into<String>, b: impl Into<String>) -> Key {
    (a.into(), b.into())
}

#[derive(Clone, Debug)]
pub struct Row {
    pub value: Value,
    pub unit: Option<String>,
    pub typ: &'static str,
}

/// A version's report, normalised: `rows` maps `(key, metric)` to its value;
/// `shard` is the per-version file's content; `spread` maps `(key, metric)`
/// to the value's run-to-run spread, where reported, and `targets` to the
/// target it was built for (DATA.md "Targets"); `sources` is the report's
/// `sources`, and `locations` what they and `locate` resolve to (DATA.md
/// "Locations"). `outside` is the keys of the `n/a` features outside their
/// subject's role (DATA.md "Roles"). `measured` is the columns measured at
/// another commit than the report's, and which (DATA.md "conformance").
#[derive(Clone, Debug, Default)]
pub struct Norm {
    pub rows: IndexMap<Key, Row>,
    pub shard: Value,
    pub commit: Option<String>,
    pub toolchain: Option<String>,
    pub run: Option<String>,
    pub spread: HashMap<Key, Value>,
    pub targets: HashMap<Key, String>,
    pub sources: Map<String, Value>,
    pub locations: Map<String, Value>,
    pub outside: HashSet<String>,
    pub measured: Map<String, Value>,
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

/// The runs a `ci` source reads, from its repository's URL and branch.
pub type Runs = dyn Fn(&str, &str, Option<&str>) -> Result<Vec<Value>, SourceError>;

pub(crate) struct Collector<'a> {
    cfgs: &'a IndexMap<String, RepoCfg>,
    cache: PathBuf,
    locals: HashMap<String, PathBuf>,
    network: bool,
    runs: Box<Runs>,
    repos: HashMap<String, Result<Repo, String>>,

    /// Each published fuzz source's versions, for the conformance sources' checks.
    fuzz: HashMap<String, Vec<Version>>,
}

impl<'a> Collector<'a> {
    pub(crate) fn new(
        cfgs: &'a IndexMap<String, RepoCfg>,
        cache: PathBuf,
        locals: HashMap<String, PathBuf>,
        network: bool,
    ) -> Self {
        Collector {
            cfgs,
            cache,
            locals,
            network,
            runs: Box::new(github::runs),
            repos: HashMap::new(),
            fuzz: HashMap::new(),
        }
    }

    /// Clone or fetch, in parallel, every cached repository the sources
    /// read, with the branches they read.
    pub fn sync(&mut self, sources: &[Source]) {
        let mut branches: IndexMap<&str, Vec<&str>> = IndexMap::new();

        for s in sources {
            let repos = [
                Some(s.repo.as_str()),
                s.features.as_ref().map(|f| f.repo.as_str()),
                s.locate.as_ref().map(|l| l.repo.as_str()),
            ];

            for r in repos.into_iter().flatten().filter(|r| !self.locals.contains_key(*r)) {
                let bs = branches.entry(r).or_insert_with(|| vec![self.cfgs[r].default_branch.as_str()]);

                if r == s.repo && !bs.contains(&s.branch.as_str()) {
                    bs.push(&s.branch);
                }
            }
        }

        let synced: Vec<(String, Result<Repo, String>)> = std::thread::scope(|scope| {
            let jobs: Vec<_> = branches
                .iter()
                .map(|(name, bs)| {
                    let (cfg, path) = (&self.cfgs[*name], self.cache.join(name));

                    scope.spawn(move || {
                        (name.to_string(), git::sync(&path, &cfg.url, bs).map(|()| Repo::new(cfg, &path)))
                    })
                })
                .collect();

            jobs.into_iter().map(|j| j.join().expect("a sync thread")).collect()
        });

        self.repos.extend(synced);
    }

    /// Read `ci` sources' runs with `runs` instead of the GitHub API.
    pub fn with_runs(mut self, runs: Box<Runs>) -> Self {
        self.runs = runs;

        self
    }

    fn repo(&mut self, name: &str) -> Result<&Repo, SourceError> {
        let (cfgs, cache, locals) = (self.cfgs, &self.cache, &self.locals);
        let repo = self.repos.entry(name.to_string()).or_insert_with(|| match locals.get(name) {
            Some(path) if !path.exists() => Err(format!("local checkout {} not found", path.display())),
            Some(path) => Ok(Repo::new(&cfgs[name], path)),
            None => {
                let path = cache.join(name);

                git::sync(&path, &cfgs[name].url, &[&cfgs[name].default_branch]).map(|()| Repo::new(&cfgs[name], &path))
            }
        });

        repo.as_ref().map_err(|e| SourceError(e.clone()))
    }

    /// A file at the tip of a repository's default branch, or None.
    fn read_default(&mut self, repo: &str, path: &str) -> Result<Option<Vec<u8>>, SourceError> {
        let branch = self.cfgs[repo].default_branch.clone();
        let repo = self.repo(repo)?;

        repo.file(&repo.branch(&branch)?, path)
    }

    /// The source's catalog, empty when it names none.
    fn catalog_for(&mut self, src: &Source) -> Result<Catalog, SourceError> {
        let Some(spec) = &src.features else { return Ok(Catalog::default()) };
        let Some(raw) = self.read_default(&spec.repo, &spec.path)? else {
            let branch = &self.cfgs[&spec.repo].default_branch;
            return Err(SourceError(format!("features file {} not found on {branch}", spec.path)));
        };

        let json = spec.path.ends_with(".json");
        let doc = if json {
            serde_json::from_slice(&raw).map_err(|e| e.to_string())
        } else {
            String::from_utf8(raw).map_err(|e| e.to_string()).and_then(|t| parse_config(&spec.path, &t))
        };

        let bad = |e: String| SourceError(format!("features file doesn't parse: {e}"));
        let doc = doc.map_err(bad)?;
        let project = src.project.as_deref().expect("a conformance source's project");

        match doc.get("project") {
            Some(Value::String(p)) if p == project => {}
            None => return Err(bad(format!("it names no `project`; it should be {project}"))),
            Some(p) => return Err(SourceError(format!("features file is project {p}'s, not {project}'s"))),
        }

        let mut features = if json { catalog::feature_map(&doc) } else { catalog::catalog_map(&doc) }.map_err(bad)?;

        // The suite is in the catalog's repository, at the same tip.
        let suite = match doc.get("suite") {
            None => None,
            Some(Value::String(path)) if !path.is_empty() => match self.read_default(&spec.repo, path)? {
                None => {
                    return Err(SourceError(format!(
                        "suite {path} not found on {}",
                        self.cfgs[&spec.repo].default_branch
                    )));
                }
                Some(raw) => Some(catalog::suite(&raw).map_err(|e| SourceError(format!("suite {path}: {e}")))?),
            },
            Some(_) => return Err(bad("`suite` must be a path".into())),
        };

        catalog::expand_tests(&mut features, suite.as_deref()).map_err(bad)?;
        let roles = catalog::role_map(&doc, &features).map_err(bad)?;

        // `since` names a release: a tag of the project's repo, where the catalog is.
        let releases: Vec<String> = self.repo(&spec.repo)?.tags()?.into_iter().map(|t| t.version).collect();

        catalog::check_since(&features, &releases).map_err(bad)?;

        Ok(Catalog { features, roles, releases: Some(releases) })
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

        let parsed = match self.read_default(&src.repo, path)? {
            None => Err(format!("ledger {path} not found on {}", self.cfgs[&src.repo].default_branch)),
            Some(raw) => {
                let norm =
                    if src.kind == "bench" { catalog::normalise_ledger } else { catalog::normalise_acknowledged };

                String::from_utf8(raw)
                    .map_err(|e| e.to_string())
                    .and_then(|t| parse_config(path, &t))
                    .and_then(|d| norm(&d))
                    .map_err(|e| format!("ledger doesn't parse: {e}"))
            }
        };

        let mut entries = match parsed {
            Ok(e) => e,
            Err(e) => {
                warn(&format!("{}: {e}", src.id));
                return Ok(Some(Vec::new()));
            }
        };

        let branch = self.cfgs[&src.repo].default_branch.clone();
        let repo = self.repo(&src.repo)?;
        let prs = repo.pr_commits(&repo.branch(&branch)?)?;
        let commits: Vec<&str> = entries.iter().filter_map(|e| e.get("commit")?.as_str()).collect();
        let mut resolved = repo.resolve(&commits)?.into_iter();

        let merged: Vec<String> = entries
            .iter()
            .map(|e| match e.get("pr").and_then(Value::as_i64) {
                Some(pr) => prs.get(&pr).cloned(),
                None => resolved.next().flatten(),
            })
            .map(Option::unwrap_or_default)
            .collect();

        // Versions whose measured commit isn't in the repository contain nothing.
        let known: Vec<String> = repo
            .resolve(&versions.iter().map(|v| v.commit.as_str()).collect::<Vec<_>>())?
            .into_iter()
            .flatten()
            .collect();

        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        let contains = repo.containing(&known, &merged.iter().map(String::as_str).collect::<Vec<_>>())?;

        for (e, contains) in entries.iter_mut().zip(contains) {
            let first = known.iter().zip(contains).find_map(|(c, yes)| yes.then_some(*c));
            let version = first.and_then(|c| versions.iter().position(|v| v.commit == c));
            e.insert("version".into(), version.into());
        }

        Ok(Some(entries))
    }

    fn meta(&self, src: &Source) -> Meta {
        Meta {
            id: src.id.clone(),
            kind: src.kind.clone(),
            title: src.title.clone(),
            repo: src.repo.clone(),
            repo_url: self.cfgs[&src.repo].url.clone(),
            branch: src.branch.clone(),
            path: src.path.clone(),
            matrix: src.matrix.clone(),
            evidence: if src.kind == "conformance" {
                json!({"fuzz": src.evidence.fuzz, "bench": src.evidence.bench})
            } else {
                Value::Null
            },
        }
    }

    fn collect_ci(&mut self, src: &Source, out: &Path) -> Result<String, SourceError> {
        if !self.network {
            return Err(SourceError("ci needs the network (--no-network)".into()));
        }

        let cfg = &self.cfgs[&src.repo];
        let token = ["GITHUB_TOKEN", "GH_TOKEN"].iter().find_map(|k| std::env::var(k).ok().filter(|t| !t.is_empty()));
        let runs = (self.runs)(&cfg.url, &cfg.default_branch, token.as_deref())?;

        if runs.is_empty() {
            return Err(SourceError("no completed runs on the default branch".into()));
        }

        let repo = self.repo(&src.repo)?;

        repo.branch(&src.branch)?; // fetches tags and the branch in a cache clone

        let shas: Vec<&str> = runs.iter().map(|r| r["head_sha"].as_str().unwrap_or("")).collect();
        let resolved = repo.resolve(&shas)?;
        let (mut versions, mut missing) = (Vec::new(), 0);

        // the API is newest first; walk oldest first
        for (r, full) in runs.iter().zip(resolved).rev() {
            let mut norm = normalise::run(r);
            let cycle = match &full {
                Some(full) => repo.cycle(full)?,
                None => {
                    missing += 1;

                    UNRELEASED.to_string()
                }
            };

            norm.commit = full.or(norm.commit.take());

            let started = r["run_started_at"].as_str().filter(|s| !s.is_empty()).or(r["created_at"].as_str());
            let date = started.and_then(utc).ok_or_else(|| SourceError("a run without a start time".into()))?;
            let commit = norm.commit.clone().unwrap_or_default();

            versions.push(Version::new(format!("run-{}", r["id"]), commit, date, cycle, norm));
        }

        if missing > 0 {
            warn(&format!("{}: {missing} runs measured commits not in {}; counted as unreleased", src.id, src.repo));
        }

        versions.sort_by(|a, b| a.date.cmp(&b.date));

        let tags = tag_map(repo.tags()?);

        Ok(publish_source(out, &self.meta(src), &mut versions, &tags, None, None, None)?)
    }

    /// Publish one source; returns the index path.
    pub fn collect(&mut self, src: &Source, out: &Path) -> Result<String, SourceError> {
        if src.kind == "ci" {
            return self.collect_ci(src, out);
        }

        let path = src.path.as_deref().expect("a path on every source but ci");
        let repo = self.repo(&src.repo)?;
        let commits = repo.history(&repo.branch(&src.branch)?, path)?;
        let blobs: Vec<String> = commits.iter().filter_map(|c| c.2.clone()).collect();

        let mut contents = repo.blobs(&blobs)?.into_iter();

        let read = |raw: &[u8]| -> Result<Norm, String> {
            let report: Value = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
            let mut norm = normalise::normaliser(&src.kind)(&report)?;
            norm.sources = match report.get("sources") {
                None | Some(Value::Null) => Map::new(),
                Some(Value::Object(m)) => m.clone(),
                Some(_) => return Err("`sources` is not an object".into()),
            };

            Ok(norm)
        };

        let mut parsed = Vec::new();

        for (h, date, blob) in commits {
            let Some(raw) = blob.and_then(|_| contents.next().flatten()) else { continue }; // the commit deleted the file
            let norm =
                read(&raw).map_err(|e| SourceError(format!("report at {} doesn't parse: {e}", prefix(&h, 10))))?;
            parsed.push((h, date, norm));
        }

        if parsed.is_empty() {
            return Err(SourceError(format!("path not found on branch {}", src.branch)));
        }

        parsed.sort_by(|a, b| a.1.cmp(&b.1)); // by date, stable

        // Claims published a column at a time are one version, the last of them.
        if src.kind == "conformance" {
            parsed.reverse();
            parsed.dedup_by(|a, b| a.2.commit.is_some() && a.2.commit == b.2.commit);
            parsed.reverse();
        }

        let measured: Vec<&str> = parsed.iter().map(|(h, _, n)| n.commit.as_deref().unwrap_or(h)).collect();
        let resolved = repo.resolve(&measured)?;

        let mut versions = Vec::new();

        for ((h, date, norm), full) in parsed.into_iter().zip(resolved) {
            let measured = norm.commit.clone().unwrap_or_else(|| h.clone());
            let (commit, cycle) = match full {
                Some(full) => (full.clone(), repo.cycle(&full)?),
                None => {
                    let (m, v) = (prefix(&measured, 12), prefix(&h, 10));
                    warn(&format!(
                        "{}: measured commit {m} (version {v}) is not in {}; counted as unreleased",
                        src.id, src.repo
                    ));

                    (measured, UNRELEASED.to_string())
                }
            };

            versions.push(Version::new(h, commit, date, cycle, norm));
        }

        self.locate(src, &mut versions)?;
        let repo = self.repo(&src.repo)?;
        let tags = tag_map(repo.tags()?);

        let mut catalog = if src.kind == "conformance" { Some(self.catalog_for(src)?) } else { None };

        let mut ledger =
            if matches!(src.kind.as_str(), "bench" | "conformance") { self.ledger_for(src, &versions)? } else { None };

        if let Some(cat) = catalog.as_mut() {
            let checked = cat.features.values().any(|f| f.checks.as_ref().is_some_and(|c| !c.is_empty()));
            if checked && src.evidence.fuzz.is_none() {
                warn(&format!("{}: its catalog checks levels by fuzz, but it names no `evidence.fuzz`", src.id));
            }

            let fuzz = src.evidence.fuzz.as_ref().and_then(|id| self.fuzz.get(id)).map(Vec::as_slice);
            verdicts::judge(&mut versions, cat, ledger.as_deref_mut(), fuzz).map_err(SourceError)?;
        }

        let steps = if src.kind == "bench" {
            self.steps_for(src, &versions, ledger.as_deref().unwrap_or_default())?
        } else {
            None
        };
        let meta = self.meta(src);
        let index =
            publish_source(out, &meta, &mut versions, &tags, catalog.as_ref(), ledger.as_deref(), steps.as_deref())?;
        if src.kind == "fuzz" {
            self.fuzz.insert(src.id.clone(), versions);
        }

        Ok(index)
    }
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
    run_inner(opts, runs).unwrap_or_else(|e| {
        eprintln!("error: {}", e.0);

        2
    })
}

fn run_inner(opts: &Options, runs: Option<Box<Runs>>) -> Result<i32, ConfigError> {
    let Config { site, comparisons, projects, matrices, repos, sources, components } = load_config(&opts.sources)?;
    let io = |e: std::io::Error| ConfigError(format!("{}: {e}", opts.out.display()));

    reset_out(&opts.out).map_err(io)?;

    let mut col = Collector::new(&repos, opts.cache.clone(), opts.locals.clone(), opts.network);

    if let Some(runs) = runs {
        col = col.with_runs(runs);
    }

    col.sync(&sources);
    let mut entries = vec![Value::Null; sources.len()];
    let mut bad = false;

    // Conformance sources last: their checks read the fuzz sources' versions.
    let mut order: Vec<usize> = (0..sources.len()).collect();
    order.sort_by_key(|&i| sources[i].kind == "conformance");

    for i in order {
        let src = &sources[i];
        let index = col.collect(src, &opts.out).map_err(|e| {
            bad = true;
            warn(&format!("{}: unpublished: {}", src.id, e.0));

            e.0
        });

        entries[i] = manifest_entry(&col.meta(src), index);
    }

    write_manifest(&opts.out, &entries, &site, &comparisons, &projects, &matrices, &components).map_err(io)?;

    Ok(if opts.strict && bad { 1 } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_normalises_offsets() {
        assert_eq!(utc("2026-01-02T10:00:00+02:00").as_deref(), Some("2026-01-02T08:00:00Z"));
        assert_eq!(utc("2026-01-02T10:00:00Z").as_deref(), Some("2026-01-02T10:00:00Z"));
    }
}
