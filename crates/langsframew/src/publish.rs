//! Commits reports to the `reports` branch, where langsframew reads them.
//!
//! Each report lands at the branch's root under its own file name; the rest
//! of the branch is kept. `readme` sets the branch's README.md. Every publish
//! is one commit on top of the branch, so its history is the series of
//! reports (`git log origin/reports -- rust.bench.json`), and a commit's raw
//! URL keeps pointing at that report.
//!
//! The branch isn't the default branch, so no ruleset covers it, and nothing
//! is ever pushed to the default branch. The workflows call this only on a
//! push to the default branch, on `schedule`, and on `workflow_dispatch` from
//! it; never on a pull request.
//!
//! A report names the commit it measured (`commit`), and the publish commit's
//! message names the branch it was measured on: the run's `GITHUB_REF_NAME`,
//! never a fixed name. One older than the report already published (an
//! ancestor of its commit) is skipped, so a slow run can't replace a newer
//! one; that needs the history, so check out with `fetch-depth: 0`. A push
//! that loses a race with another publish is retried on top of it: each
//! report is its own file, so they never conflict.
//!
//! A dry run builds the commit and prints what it would push, and pushes
//! nothing; it needs no write access.

use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const REMOTE: &str = "origin";
const ATTEMPTS: u64 = 5;
const NAME: &str = "github-actions[bot]";
const EMAIL: &str = "41898282+github-actions[bot]@users.noreply.github.com";

pub type Result<T> = std::result::Result<T, String>;

pub struct Git {
    /// Where to run, the current directory by default.
    pub dir: Option<PathBuf>,
    /// GitHub Actions' variables (`GITHUB_*`) this publish reads.
    pub vars: HashMap<String, String>,
}

pub struct Out {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Git {
    pub fn from_env() -> Git {
        Git { dir: None, vars: std::env::vars().filter(|(k, _)| k.starts_with("GITHUB_")).collect() }
    }

    fn var(&self, k: &str) -> Option<&str> {
        self.vars.get(k).map(String::as_str)
    }

    pub fn run(&self, args: &[&str], input: Option<&str>) -> Result<Out> {
        let mut cmd = Command::new("git");
        if let Some(d) = &self.dir {
            cmd.current_dir(d);
        }
        cmd.args(args)
            .env("GIT_AUTHOR_NAME", NAME)
            .env("GIT_AUTHOR_EMAIL", EMAIL)
            .env("GIT_COMMITTER_NAME", NAME)
            .env("GIT_COMMITTER_EMAIL", EMAIL)
            .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("git {}: {e}", args.join(" ")))?;
        if let Some(text) = input {
            child.stdin.take().expect("piped").write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        }
        let o = child.wait_with_output().map_err(|e| e.to_string())?;
        Ok(Out {
            code: o.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
        })
    }

    pub fn ok(&self, args: &[&str], input: Option<&str>) -> Result<String> {
        let o = self.run(args, input)?;
        if o.code != 0 {
            return Err(format!("git {} failed:\n{}", args.join(" "), o.stderr));
        }
        Ok(o.stdout)
    }

    /// The branch's head, or None if it doesn't exist yet.
    fn fetch(&self, branch: &str) -> Result<Option<String>> {
        let r = format!("refs/remotes/{REMOTE}/{branch}");
        let fetched = self.run(&["fetch", "--no-tags", REMOTE, &format!("+refs/heads/{branch}:{r}")], None)?;
        if fetched.code != 0 {
            if fetched.stderr.contains("couldn't find remote ref") {
                return Ok(None);
            }
            return Err(format!("fetching {branch} failed:\n{}", fetched.stderr));
        }
        Ok(Some(self.ok(&["rev-parse", &r], None)?.trim().to_string()))
    }

    /// The `commit` of the report `name` already on the branch, if any.
    fn published_commit(&self, parent: Option<&str>, name: &str) -> Result<Option<Value>> {
        let Some(parent) = parent else { return Ok(None) };
        let shown = self.run(&["show", &format!("{parent}:{name}")], None)?;
        if shown.code != 0 {
            return Ok(None);
        }
        Ok(serde_json::from_str::<Value>(&shown.stdout).ok().and_then(|v| v.get("commit").cloned()))
    }

    /// Whether `ours` is a strict ancestor of `theirs`. An unknown commit
    /// (not in this clone's history) counts as not older.
    fn is_older(&self, ours: &str, theirs: &str) -> Result<bool> {
        if ours == theirs {
            return Ok(false);
        }
        Ok(self.run(&["merge-base", "--is-ancestor", ours, theirs], None)?.code == 0)
    }

    /// The branch the reports were measured on: the workflow's branch
    /// (`GITHUB_REF_NAME` when `GITHUB_REF` is a branch), else the
    /// checkout's branch, else `HEAD` for a detached checkout.
    fn source_branch(&self) -> Result<String> {
        if let (Some(r), Some(name)) = (self.var("GITHUB_REF"), self.var("GITHUB_REF_NAME"))
            && r.starts_with("refs/heads/")
            && !name.is_empty()
        {
            return Ok(name.to_string());
        }
        let b = self.run(&["rev-parse", "--abbrev-ref", "HEAD"], None)?.stdout.trim().to_string();
        Ok(if b.is_empty() { "HEAD".into() } else { b })
    }

    /// `(commit, published)`: a commit on `parent` with `reports`, or None
    /// if there's nothing new; and the names it publishes.
    pub fn build(
        &self,
        parent: Option<&str>,
        reports: &[PathBuf],
        readme: Option<&Path>,
    ) -> Result<(Option<String>, Vec<String>)> {
        let mut entries: BTreeMap<String, String> = BTreeMap::new();
        if let Some(p) = parent {
            for line in self.ok(&["ls-tree", p], None)?.lines() {
                if let Some((meta, name)) = line.split_once('\t') {
                    entries.insert(name.to_string(), meta.to_string());
                }
            }
        }
        let (mut published, mut commits) = (Vec::new(), Vec::new());
        for report in reports {
            let text = std::fs::read_to_string(report).map_err(|e| format!("{}: {e}", report.display()))?;
            let ours = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v.get("commit").and_then(Value::as_str).map(str::to_string))
                .ok_or_else(|| format!("{}: no `commit` in the report", report.display()))?;
            let name = report.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if let Some(Value::String(theirs)) = self.published_commit(parent, &name)?
                && !theirs.is_empty()
                && self.is_older(&ours, &theirs)?
            {
                println!(
                    "{name}: skipped, it measured {}, older than the published {}",
                    crate::collect::prefix(&ours, 12),
                    crate::collect::prefix(&theirs, 12)
                );
                continue;
            }
            let blob = self.ok(&["hash-object", "-w", &report.to_string_lossy()], None)?.trim().to_string();
            entries.insert(name.clone(), format!("100644 blob {blob}"));
            published.push(name);
            commits.push(ours);
        }
        if published.is_empty() {
            return Ok((None, Vec::new()));
        }
        if let Some(r) = readme {
            let blob = self.ok(&["hash-object", "-w", &r.to_string_lossy()], None)?.trim().to_string();
            entries.insert("README.md".into(), format!("100644 blob {blob}"));
        }
        let listing: String = entries.iter().map(|(n, m)| format!("{m}\t{n}\n")).collect();
        let tree = self.ok(&["mktree"], Some(&listing))?.trim().to_string();
        if let Some(p) = parent
            && self.ok(&["rev-parse", &format!("{p}^{{tree}}")], None)?.trim() == tree
        {
            println!("The branch already has these reports.");
            return Ok((None, Vec::new()));
        }
        let var = |k: &str| self.var(k).unwrap_or("None");
        let url = match self.var("GITHUB_RUN_ID").filter(|r| !r.is_empty()) {
            Some(run) => format!("{}/{}/actions/runs/{run}", var("GITHUB_SERVER_URL"), var("GITHUB_REPOSITORY")),
            None => "a local run".into(),
        };
        let mut measured: Vec<&String> = commits.iter().collect();
        measured.sort();
        measured.dedup();
        let measured: Vec<&str> = measured.into_iter().map(String::as_str).collect();
        let message = format!(
            "Publish {} for {}@{}\n\nMeasured at {}, by {url}.\n",
            published.join(", "),
            self.source_branch()?,
            crate::collect::prefix(&commits[0], 12),
            measured.join(", ")
        );
        let mut args = vec!["commit-tree", tree.as_str(), "-F", "-"];
        if let Some(p) = parent {
            args.extend(["-p", p]);
        }
        Ok((Some(self.ok(&args, Some(&message))?.trim().to_string()), published))
    }
}

pub fn main(reports: &[PathBuf], branch: &str, readme: Option<&Path>, dry_run: bool) -> Result<()> {
    let git = Git::from_env();
    for attempt in 1..=ATTEMPTS {
        let parent = git.fetch(branch)?;
        println!("{branch}: {}", parent.as_deref().unwrap_or("not created yet; this publish creates it"));
        let (commit, published) = git.build(parent.as_deref(), reports, readme)?;
        let Some(commit) = commit else { return Ok(()) };
        println!("Commit {commit} publishes {}:", published.join(", "));
        println!("{}", git.ok(&["show", "--stat", "--format=%B", &commit], None)?);
        if dry_run {
            println!("Dry run: not pushing {commit} to {branch}.");
            return Ok(());
        }
        let pushed = git.run(&["push", REMOTE, &format!("{commit}:refs/heads/{branch}")], None)?;
        if pushed.code == 0 {
            println!("Pushed {commit} to {branch}.");
            return Ok(());
        }
        println!("Push attempt {attempt} failed, retrying on the new head:\n{}", pushed.stderr);
        std::thread::sleep(std::time::Duration::from_secs(attempt * 3));
    }
    Err(format!("couldn't push to {branch} after {ATTEMPTS} attempts"))
}
