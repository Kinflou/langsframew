//! One repository, read through `git` only.

use super::{RepoCfg, SourceError, utc};
use regex::Regex;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::LazyLock;

static PR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^Merge pull request #(\d+) |\(#(\d+)\)$").unwrap());
static HEX_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9a-fA-F]{7,64}$").unwrap());

#[derive(Clone, Debug)]
pub struct Tag {
    pub name: String,
    pub version: String,
    pub commit: String,
    pub date: String,
}

/// Only the read-only commands log, show, rev-list, merge-base,
/// for-each-ref, cat-file and rev-parse are used on a `--local` checkout;
/// clone and fetch run only in the cache.
pub struct Repo {
    pub name: String,
    url: String,
    tag_re: Regex,
    path: PathBuf,
    writable: bool,
    ancestors: RefCell<HashMap<(String, String), bool>>,
    resolved: RefCell<HashMap<String, Option<String>>>,
    tags: RefCell<Option<Vec<Tag>>>,
    fetched: RefCell<HashSet<String>>,
    prepared: RefCell<bool>,
}

fn last_line(out: &Output) -> String {
    let err = String::from_utf8_lossy(&out.stderr);
    match err.trim().lines().last() {
        Some(l) => l.to_string(),
        None => out.status.code().map_or("signal".into(), |c| c.to_string()),
    }
}

impl Repo {
    pub fn new(cfg: &RepoCfg, path: &Path, writable: bool) -> Repo {
        Repo {
            name: cfg.name.clone(),
            url: cfg.url.clone(),
            tag_re: cfg.tag_re.clone(),
            path: path.to_path_buf(),
            writable,
            ancestors: RefCell::default(),
            resolved: RefCell::default(),
            tags: RefCell::default(),
            fetched: RefCell::default(),
            prepared: RefCell::new(false),
        }
    }

    fn run(&self, args: &[&str]) -> Result<Output, SourceError> {
        Command::new("git")
            .arg("-C")
            .arg(&self.path)
            .args(args)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .map_err(|e| SourceError(format!("git {} failed in {}: {e}", args[0], self.name)))
    }

    fn git(&self, args: &[&str]) -> Result<Output, SourceError> {
        let p = self.run(args)?;
        if !p.status.success() {
            return Err(SourceError(format!("git {} failed in {}: {}", args[0], self.name, last_line(&p))));
        }
        Ok(p)
    }

    fn stdout(&self, args: &[&str]) -> Result<String, SourceError> {
        Ok(String::from_utf8_lossy(&self.git(args)?.stdout).into_owned())
    }

    /// Make `origin/<branch>` and the tags available (cache clones only).
    fn prepare(&self, branch: &str) -> Result<(), SourceError> {
        if !self.writable {
            return Ok(());
        }
        if !*self.prepared.borrow() {
            if !self.path.join(".git").exists() && !self.path.join("HEAD").exists() {
                if let Some(parent) = self.path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let p = Command::new("git")
                    .args(["clone", "--filter=blob:none", "--no-checkout", &self.url])
                    .arg(&self.path)
                    .env("GIT_TERMINAL_PROMPT", "0")
                    .output()
                    .map_err(|e| SourceError(format!("cannot clone {}: {e}", self.url)))?;
                if !p.status.success() {
                    let _ = std::fs::remove_dir_all(&self.path);
                    return Err(SourceError(format!("cannot clone {}: {}", self.url, last_line(&p))));
                }
            }
            self.git(&["fetch", "--quiet", "--tags", "--force", "origin"])?;
            *self.prepared.borrow_mut() = true;
        }
        if !self.fetched.borrow().contains(branch) {
            let spec = format!("+refs/heads/{branch}:refs/remotes/origin/{branch}");
            let p = self.run(&["fetch", "--quiet", "origin", &spec])?;
            if !p.status.success() {
                if String::from_utf8_lossy(&p.stderr).contains("couldn't find remote ref") {
                    return Err(SourceError(format!("branch {branch} not found in {}", self.name)));
                }
                self.git(&["fetch", "--quiet", "origin", &spec])?;
            }
            self.fetched.borrow_mut().insert(branch.to_string());
        }
        Ok(())
    }

    pub fn ref_(&self, branch: &str) -> Result<String, SourceError> {
        self.prepare(branch)?;
        let r = format!("refs/remotes/origin/{branch}");
        let p = self.run(&["rev-parse", "--verify", "--quiet", &format!("{r}^{{commit}}")])?;
        if !p.status.success() {
            return Err(SourceError(format!("branch {branch} not found in {}", self.name)));
        }
        Ok(r)
    }

    /// The tags the repository's `tag` pattern matches, oldest first.
    pub fn tags(&self) -> Result<Vec<Tag>, SourceError> {
        if let Some(t) = &*self.tags.borrow() {
            return Ok(t.clone());
        }
        let fmt = "%(refname:strip=2)%09%(objectname)%09%(*objectname)%09\
                   %(committerdate:iso-strict)%09%(*committerdate:iso-strict)";
        let out = self.stdout(&["for-each-ref", &format!("--format={fmt}"), "refs/tags"])?;
        let mut tags = Vec::new();
        for line in out.lines() {
            let mut f: Vec<&str> = line.split('\t').collect();
            f.resize(5, "");
            let (name, obj, peeled, cdate, pdate) = (f[0], f[1], f[2], f[3], f[4]);
            let Some(m) = self.tag_re.captures(name) else { continue };
            // A `version` group that took no part in the match: not a release tag.
            let Some(version) = m.name("version") else { continue };
            let (commit, date) = if !peeled.is_empty() { (peeled, pdate) } else { (obj, cdate) };
            if date.is_empty() {
                continue;
            }
            let Some(date) = utc(date) else { continue };
            tags.push(Tag { name: name.into(), version: version.as_str().into(), commit: commit.into(), date });
        }
        tags.sort_by(|a, b| (&a.date, &a.name).cmp(&(&b.date, &b.name)));
        *self.tags.borrow_mut() = Some(tags.clone());
        Ok(tags)
    }

    /// Full hex of a commit that exists here, else None.
    pub fn resolve_commit(&self, rev: &str) -> Result<Option<String>, SourceError> {
        if !HEX_RE.is_match(rev) {
            return Ok(None);
        }
        if let Some(r) = self.resolved.borrow().get(rev) {
            return Ok(r.clone());
        }
        let p = self.run(&["rev-parse", "--verify", "--quiet", &format!("{rev}^{{commit}}")])?;
        let r = p.status.success().then(|| String::from_utf8_lossy(&p.stdout).trim().to_string());
        self.resolved.borrow_mut().insert(rev.to_string(), r.clone());
        Ok(r)
    }

    /// Whether `commit`'s history contains `ancestor`.
    pub fn contains(&self, ancestor: &str, commit: &str) -> Result<bool, SourceError> {
        let k = (ancestor.to_string(), commit.to_string());
        if let Some(r) = self.ancestors.borrow().get(&k) {
            return Ok(*r);
        }
        let p = self.run(&["merge-base", "--is-ancestor", ancestor, commit])?;
        let r = match p.status.code() {
            Some(0) => true,
            Some(1) => false,
            _ => return Err(SourceError(format!("git merge-base failed in {}", self.name))),
        };
        self.ancestors.borrow_mut().insert(k, r);
        Ok(r)
    }

    /// The oldest tag whose history contains `commit`, or None.
    pub fn cycle_tag(&self, commit: &str) -> Result<Option<Tag>, SourceError> {
        for tag in self.tags()? {
            if self.contains(commit, &tag.commit)? {
                return Ok(Some(tag));
            }
        }
        Ok(None)
    }

    /// `(commit, date)`, first-parent, oldest first, for commits touching `path`.
    pub fn history(&self, r: &str, path: &str) -> Result<Vec<(String, String)>, SourceError> {
        let out = self.stdout(&["log", "--first-parent", "--reverse", "--format=%H%x09%cI", r, "--", path])?;
        let mut res = Vec::new();
        for line in out.lines() {
            let (h, d) = line.split_once('\t').unwrap_or((line, ""));
            let d = utc(d).ok_or_else(|| SourceError(format!("git log gave a bad date in {}: {d}", self.name)))?;
            res.push((h.to_string(), d));
        }
        Ok(res)
    }

    /// `{pull request number: the first-parent commit that merged it}` on
    /// `r`, from "Merge pull request #N" or a trailing "(#N)" in the subject.
    pub fn pr_commits(&self, r: &str) -> Result<HashMap<i64, String>, SourceError> {
        let out = self.stdout(&["log", "--first-parent", "--format=%H%x09%s", r])?;
        let mut res = HashMap::new();
        for line in out.lines() {
            let (h, subj) = line.split_once('\t').unwrap_or((line, ""));
            if let Some(m) = PR_RE.captures(subj)
                && let Some(n) = m.get(1).or(m.get(2)).and_then(|n| n.as_str().parse().ok())
            {
                res.entry(n).or_insert_with(|| h.to_string());
            }
        }
        Ok(res)
    }

    pub fn show(&self, rev: &str, path: &str) -> Result<Option<Vec<u8>>, SourceError> {
        let p = self.run(&["show", &format!("{rev}:{path}")])?;
        Ok(p.status.success().then_some(p.stdout))
    }
}
