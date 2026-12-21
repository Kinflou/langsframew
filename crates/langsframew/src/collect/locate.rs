//! Where a key's file is (DATA.md "Locations"): a report's `sources` and a
//! source's `locate`, resolved to files at a commit.

//
use std::collections::{BTreeSet, HashMap};

//
use super::config::Source;
use super::{Collector, Norm, SourceError, Version, warn};

//
use serde_json::{Value, json};

/// One key's file, before it's resolved: from the report (`named`) or a template.
struct Ask {
    key: String,
    repo: String,
    commit: Option<String>,
    path: String,
    span: Option<(u64, u64)>,
    named: bool,
}

/// The keys a template locates: a version's row keys, or a conformance
/// report's test ids.
pub(crate) fn keys(kind: &str, norm: &Norm) -> BTreeSet<String> {
    if kind != "conformance" {
        return norm.rows.keys().map(|(k, _)| k.clone()).collect();
    }

    let claims = norm.shard["subjects"].as_object().into_iter().flat_map(|s| s.values()).filter_map(Value::as_object);
    claims
        .flat_map(|c| c.values())
        .flat_map(|c| ["proven_by", "failing"].map(|f| &c[f]))
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|t| Some(t.as_str()?.to_string()))
        .collect()
}

/// A `sources` entry: `{ path, span?, repo?, commit? }`.
fn parse(key: &str, s: &Value, repo: &str) -> Result<Ask, String> {
    let s = s.as_object().ok_or("not an object")?;
    if let Some(k) = s.keys().find(|k| !["path", "span", "repo", "commit"].contains(&k.as_str())) {
        return Err(format!("unknown field `{k}`"));
    }

    let text = |k: &str| match s.get(k) {
        None => Ok(None),
        Some(Value::String(v)) if !v.is_empty() => Ok(Some(v.clone())),
        Some(_) => Err(format!("`{k}` is a string")),
    };
    let span = match s.get("span") {
        None => None,
        Some(v) => match v.as_array().map(|a| a.iter().map(Value::as_u64).collect::<Vec<_>>()).as_deref() {
            Some([Some(a), Some(b)]) => Some((*a, *b)),
            _ => return Err("`span` is two line numbers".into()),
        },
    };

    Ok(Ask {
        key: key.to_string(),
        repo: text("repo")?.unwrap_or_else(|| repo.to_string()),
        commit: text("commit")?,
        path: text("path")?.ok_or("no `path`")?,
        span,
        named: true,
    })
}

/// A file's number of lines.
fn lines(b: &[u8]) -> u64 {
    let n = b.iter().filter(|c| **c == b'\n').count() as u64;

    if b.last().is_some_and(|c| *c != b'\n') { n + 1 } else { n }
}

impl Collector<'_> {
    /// Fill each version's `norm.locations` from its report's `sources` and the
    /// source's `locate`. What can't be resolved is left out, with a warning
    /// when the report named it.
    pub(super) fn locate(&mut self, src: &Source, versions: &mut [Version]) -> Result<(), SourceError> {
        let mut warnings = BTreeSet::new();
        let mut asks: Vec<Vec<Ask>> = Vec::new();

        for v in versions.iter() {
            let mut a = Vec::new();
            for (key, s) in &v.norm.sources {
                match parse(key, s, &src.repo) {
                    Ok(x) if self.cfgs.contains_key(&x.repo) => a.push(x),
                    Ok(x) => _ = warnings.insert(format!("{}: sources.{key}: no repo {}", src.id, x.repo)),
                    Err(e) => _ = warnings.insert(format!("{}: sources.{key}: {e}", src.id)),
                }
            }
            if let Some(t) = &src.locate {
                for key in keys(&src.kind, &v.norm).into_iter().filter(|k| !v.norm.sources.contains_key(k)) {
                    let path = t.path.replace("{key}", &key);
                    a.push(Ask { key, repo: t.repo.clone(), commit: None, path, span: None, named: false });
                }
            }
            asks.push(a);
        }

        // The commit each one reads, and whether it's the one measured (or named).
        let mut given: HashMap<(String, String), Option<String>> = HashMap::new();
        let mut tips: HashMap<String, Option<String>> = HashMap::new();
        for a in asks.iter().flatten() {
            match &a.commit {
                Some(c) => _ = given.entry((a.repo.clone(), c.clone())).or_default(),
                None if a.repo != src.repo => _ = tips.entry(a.repo.clone()).or_default(),
                None => {}
            }
        }

        let mut repos: Vec<String> = given.keys().map(|(r, _)| r.clone()).chain(tips.keys().cloned()).collect();
        repos.sort();
        repos.dedup();

        for name in repos {
            let branch = self.cfgs[&name].default_branch.clone();
            let repo = match self.repo(&name) {
                Ok(r) => r,
                Err(e) => {
                    warnings.insert(format!("{}: repo {name} for its locations: {}", src.id, e.0));
                    continue;
                }
            };
            let wanted: Vec<String> = given.keys().filter(|(r, _)| *r == name).map(|(_, c)| c.clone()).collect();
            let full = repo.resolve(&wanted.iter().map(String::as_str).collect::<Vec<_>>())?;
            for (c, f) in wanted.into_iter().zip(full) {
                given.insert((name.clone(), c), f);
            }
            if tips.contains_key(&name) {
                tips.insert(name.clone(), repo.tip(&branch).ok());
            }
        }

        // (ask's version, ask, its commit, pinned)
        let mut resolved: Vec<(usize, Ask, String, bool)> = Vec::new();
        for (vi, a) in asks.into_iter().enumerate().flat_map(|(vi, a)| a.into_iter().map(move |x| (vi, x))) {
            let commit = match &a.commit {
                Some(c) => given.get(&(a.repo.clone(), c.clone())).cloned().flatten().map(|f| (f, true)),
                None if a.repo == src.repo => Some((versions[vi].commit.clone(), true)),
                None => tips.get(&a.repo).cloned().flatten().map(|t| (t, false)),
            };

            match commit {
                Some((c, pinned)) => resolved.push((vi, a, c, pinned)),
                None if a.named => {
                    warnings.insert(format!("{}: sources.{}: no commit {:?} in {}", src.id, a.key, a.commit, a.repo));
                }
                None => {}
            }
        }

        // Each file there is at its commit, with its length where a span needs it.
        let mut found: HashMap<(String, String, String), Option<u64>> = HashMap::new();
        let names: BTreeSet<String> = resolved.iter().map(|(_, a, ..)| a.repo.clone()).collect();

        for name in names {
            let Ok(repo) = self.repo(&name) else { continue };

            // (commit, path) → whether a span needs its length
            let mut files: HashMap<(String, String), bool> = HashMap::new();
            for (_, a, c, _) in resolved.iter().filter(|(_, a, ..)| a.repo == name) {
                *files.entry((c.clone(), a.path.clone())).or_default() |= a.span.is_some();
            }

            let files: Vec<((String, String), bool)> = files.into_iter().collect();
            let oids = repo.objects(&files.iter().map(|((c, p), _)| format!("{c}:{p}")).collect::<Vec<_>>())?;
            let measure: Vec<String> =
                files.iter().zip(&oids).filter_map(|((_, span), o)| o.clone().filter(|_| *span)).collect();
            let sizes: HashMap<String, u64> =
                measure.iter().cloned().zip(repo.blobs(&measure)?).filter_map(|(o, b)| Some((o, lines(&b?)))).collect();

            for (((c, p), _), o) in files.into_iter().zip(oids) {
                if let Some(o) = o {
                    found.insert((name.clone(), c, p), sizes.get(&o).copied());
                }
            }
        }

        for (vi, a, commit, pinned) in resolved {
            let Some(&n) = found.get(&(a.repo.clone(), commit.clone(), a.path.clone())) else {
                if a.named {
                    warnings.insert(format!(
                        "{}: sources.{}: {} isn't in {} at the commit it reads",
                        src.id, a.key, a.path, a.repo
                    ));
                }

                continue;
            };

            let span = a.span.filter(|&(x, y)| 1 <= x && x <= y && n.is_some_and(|n| y <= n));
            if let (Some(asked), None) = (a.span, span) {
                warnings.insert(format!("{}: sources.{}: span {asked:?} isn't within {}", src.id, a.key, a.path));
            }

            let base = self.cfgs[&a.repo].url.trim_end_matches('/').trim_end_matches(".git").to_string();
            let anchor = match span {
                None => String::new(),
                Some((x, y)) if x == y => format!("#L{x}"),
                Some((x, y)) => format!("#L{x}-L{y}"),
            };

            let url = format!("{base}/blob/{commit}/{}{anchor}", a.path);
            let loc = json!({"path": a.path, "span": span.map(|(x, y)| [x, y]), "commit": commit, "pinned": pinned, "url": url});
            versions[vi].norm.locations.insert(a.key, loc);
        }

        for w in warnings {
            warn(&w);
        }

        Ok(())
    }
}
