//! One repository, read through `git`. A `--local` checkout is only read;
//! clone and fetch run only in the cache, through `sync`.

//
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::LazyLock;

//
use super::{RepoCfg, SourceError, UNRELEASED, utc};

//
use regex::Regex;

static PR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^Merge pull request #(\d+) |\(#(\d+)\)$").unwrap());

#[derive(Clone, Debug)]
pub struct Tag {
    pub name: String,
    pub version: String,
    pub date: String,
}

/// The release tags, oldest first, and the commits each was the first to contain.
type Cycles = (Vec<Tag>, HashMap<String, usize>);

pub struct Repo {
    pub name: String,
    tag_re: Regex,
    path: PathBuf,
    cycles: RefCell<Option<Cycles>>,
}

/// Clone `url` into `path` (blobless) unless it's there, then fetch its tags
/// and `branches` into `origin/*`, in one fetch when every branch exists.
pub fn sync(path: &Path, url: &str, branches: &[&str]) -> Result<(), String> {
    let git = |args: &[&str]| {
        Command::new("git").args(args).env("GIT_TERMINAL_PROMPT", "0").output().map_err(|e| e.to_string())
    };

    let dir = path.to_string_lossy();
    if !path.join(".git").exists() && !path.join("HEAD").exists() {
        let p = git(&["clone", "--quiet", "--filter=blob:none", "--no-checkout", url, &dir])?;
        if !p.status.success() {
            let _ = std::fs::remove_dir_all(path);
            return Err(format!("cannot clone {url}: {}", last_line(&p)));
        }
    }

    let spec = |b: &str| format!("+refs/heads/{b}:refs/remotes/origin/{b}");
    let fetch = |specs: Vec<String>| {
        let mut args = vec!["-C", &dir, "fetch", "--quiet", "--force", "--tags", "origin"];
        args.extend(specs.iter().map(String::as_str));

        git(&args)
    };

    let p = fetch(branches.iter().map(|b| spec(b)).collect())?;
    if p.status.success() {
        return Ok(());
    }

    if !String::from_utf8_lossy(&p.stderr).contains("couldn't find remote ref") {
        return Err(format!("git fetch failed for {url}: {}", last_line(&p)));
    }

    // One of the branches is missing: fetch them one by one; reading it then says which.
    for b in branches {
        fetch(vec![spec(b)])?;
    }

    Ok(())
}

fn last_line(out: &Output) -> String {
    let err = String::from_utf8_lossy(&out.stderr);
    err.trim().lines().last().map_or_else(|| format!("{}", out.status), str::to_string)
}

impl Repo {
    pub fn new(cfg: &RepoCfg, path: &Path) -> Repo {
        Repo {
            name: cfg.name.clone(),
            tag_re: cfg.tag_re.clone(),
            path: path.to_path_buf(),
            cycles: RefCell::default(),
        }
    }

    fn cmd(&self) -> Command {
        let mut c = Command::new("git");
        c.arg("-C").arg(&self.path).env("GIT_OPTIONAL_LOCKS", "0").env("GIT_TERMINAL_PROMPT", "0");

        c
    }

    fn run(&self, args: &[&str]) -> Result<Output, SourceError> {
        self.cmd().args(args).output().map_err(|e| SourceError(format!("git {}: {e}", args[0])))
    }

    fn stdout(&self, args: &[&str]) -> Result<String, SourceError> {
        let p = self.run(args)?;
        if !p.status.success() {
            return Err(SourceError(format!("git {} failed in {}: {}", args[0], self.name, last_line(&p))));
        }

        Ok(String::from_utf8_lossy(&p.stdout).into_owned())
    }

    /// `refs/remotes/origin/<branch>`.
    pub fn branch(&self, branch: &str) -> Result<String, SourceError> {
        let r = format!("refs/remotes/origin/{branch}");
        if !self.run(&["rev-parse", "--verify", "--quiet", &format!("{r}^{{commit}}")])?.status.success() {
            return Err(SourceError(format!("branch {branch} not found in {}", self.name)));
        }

        Ok(r)
    }

    /// The release tags oldest first, and which one each commit was released in.
    fn load_cycles(&self) -> Result<(), SourceError> {
        if self.cycles.borrow().is_some() {
            return Ok(());
        }

        let fmt = "%(refname:strip=2)%09%(objectname)%09%(*objectname)%09%(committerdate:iso-strict)%09%(*committerdate:iso-strict)";
        let mut tags = Vec::new();

        for line in self.stdout(&["for-each-ref", &format!("--format={fmt}"), "refs/tags"])?.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let [name, obj, peeled, cdate, pdate] = f[..] else { continue };
            let Some(version) = self.tag_re.captures(name).and_then(|m| m.name("version")) else { continue };
            let (commit, date) = if peeled.is_empty() { (obj, cdate) } else { (peeled, pdate) };
            let Some(date) = utc(date) else { continue };
            tags.push((Tag { name: name.into(), version: version.as_str().into(), date }, commit.to_string()));
        }

        tags.sort_by(|a, b| (&a.0.date, &a.0.name).cmp(&(&b.0.date, &b.0.name)));

        // A commit's cycle is the oldest tag among those that reach it: each
        // tag marks its commit, and in topological order (children first)
        // every commit hands its mark down to its parents.
        let mut cycle: HashMap<String, usize> = HashMap::new();

        for (i, (_, c)) in tags.iter().enumerate().rev() {
            cycle.insert(c.clone(), i);
        }

        if !tags.is_empty() {
            let mut args = vec!["rev-list", "--topo-order", "--parents"];
            args.extend(tags.iter().map(|(_, c)| c.as_str()));
            for line in self.stdout(&args)?.lines() {
                let mut ids = line.split(' ');
                let Some(&mark) = ids.next().and_then(|c| cycle.get(c)) else { continue };
                for p in ids {
                    let m = cycle.entry(p.to_string()).or_insert(mark);
                    *m = (*m).min(mark);
                }
            }
        }

        *self.cycles.borrow_mut() = Some((tags.into_iter().map(|(t, _)| t).collect(), cycle));

        Ok(())
    }

    pub fn tags(&self) -> Result<Vec<Tag>, SourceError> {
        self.load_cycles()?;

        Ok(self.cycles.borrow().as_ref().expect("loaded").0.clone())
    }

    /// The version of the oldest tag whose history contains `commit` (a full
    /// hash), or `unreleased`.
    pub fn cycle(&self, commit: &str) -> Result<String, SourceError> {
        self.load_cycles()?;
        let c = self.cycles.borrow();
        let (tags, cycle) = c.as_ref().expect("loaded");

        Ok(cycle.get(commit).map_or(UNRELEASED, |&i| &tags[i].version).to_string())
    }

    /// `git cat-file --batch` over `revs`: each object's content, or None
    /// where it doesn't exist. With `check`, only the full hash.
    fn cat_file(&self, revs: &[String], check: bool) -> Result<Vec<Option<Vec<u8>>>, SourceError> {
        if revs.is_empty() {
            return Ok(Vec::new());
        }

        let mode = if check { "--batch-check=%(objectname)" } else { "--batch" };
        let fail = |e: std::io::Error| SourceError(format!("git cat-file in {}: {e}", self.name));
        let mut child =
            self.cmd().args(["cat-file", mode]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(fail)?;
        let input: String = revs.iter().map(|r| format!("{r}\n")).collect();
        let mut stdin = child.stdin.take().expect("piped");
        let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        let mut out = BufReader::new(child.stdout.take().expect("piped"));
        let mut res = Vec::with_capacity(revs.len());

        for _ in revs {
            let mut header = String::new();
            out.read_line(&mut header).map_err(fail)?;
            let header = header.trim_end();
            if header.ends_with(" missing") || header.ends_with(" ambiguous") {
                res.push(None);
            } else if check {
                res.push(Some(header.as_bytes().to_vec()));
            } else {
                let size: usize = header.rsplit(' ').next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                    SourceError(format!("git cat-file in {}: unexpected output {header:?}", self.name))
                })?;
                let mut body = vec![0; size + 1]; // and its newline
                out.read_exact(&mut body).map_err(fail)?;
                body.pop();
                res.push(Some(body));
            }
        }

        writer.join().expect("the writer").map_err(fail)?;
        child.wait().map_err(fail)?;

        Ok(res)
    }

    /// Each `rev:path`'s object id, or None where there's nothing at it.
    pub fn objects(&self, specs: &[String]) -> Result<Vec<Option<String>>, SourceError> {
        Ok(self
            .cat_file(specs, true)?
            .into_iter()
            .map(|o| o.map(|h| String::from_utf8_lossy(&h).into_owned()))
            .collect())
    }

    /// The commit at a branch's tip.
    pub fn tip(&self, branch: &str) -> Result<String, SourceError> {
        Ok(self.stdout(&["rev-parse", &self.branch(branch)?])?.trim().to_string())
    }

    /// Each `rev:path`'s content, or None where the file isn't there.
    pub fn file(&self, rev: &str, path: &str) -> Result<Option<Vec<u8>>, SourceError> {
        Ok(self.cat_file(&[format!("{rev}:{path}")], false)?.pop().flatten())
    }

    /// Each blob's content. In a blobless clone the ones not here yet are
    /// fetched first, all in one request rather than one each.
    pub fn blobs(&self, oids: &[String]) -> Result<Vec<Option<Vec<u8>>>, SourceError> {
        let input: String = oids.iter().map(|o| format!("{o}\n")).collect();
        let check = self.piped(&["cat-file", "--batch-check"], &input, true)?;
        let missing: String =
            check.lines().filter_map(|l| l.strip_suffix(" missing")).map(|o| format!("{o}\n")).collect();
        if !missing.is_empty() {
            let fetch =
                ["-c", "fetch.negotiationAlgorithm=noop", "fetch", "--quiet", "--no-tags", "--no-write-fetch-head"];
            self.piped(
                &[&fetch[..], &["--recurse-submodules=no", "--filter=blob:none", "--stdin", "origin"]].concat(),
                &missing,
                false,
            )?;
        }

        self.cat_file(oids, false)
    }

    /// `git <args>` with `input` on stdin; its stdout. `local_only` keeps a
    /// blobless clone from fetching what it lacks.
    fn piped(&self, args: &[&str], input: &str, local_only: bool) -> Result<String, SourceError> {
        let mut cmd = self.cmd();
        if local_only {
            cmd.env("GIT_NO_LAZY_FETCH", "1");
        }

        let fail = |e: std::io::Error| SourceError(format!("git {} in {}: {e}", args[0], self.name));
        let mut child =
            cmd.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(fail)?;
        let mut stdin = child.stdin.take().expect("piped");
        let input = input.to_string();
        let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        let out = child.wait_with_output().map_err(fail)?;
        writer.join().expect("the writer").map_err(fail)?;
        if !out.status.success() {
            return Err(SourceError(format!("git {} failed in {}: {}", args[0], self.name, last_line(&out))));
        }

        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// The full hash of each commit that exists here (hex revisions only).
    pub fn resolve(&self, revs: &[&str]) -> Result<Vec<Option<String>>, SourceError> {
        let hex = |r: &str| (7..=64).contains(&r.len()) && r.bytes().all(|b| b.is_ascii_hexdigit());
        let asked: Vec<String> = revs.iter().filter(|r| hex(r)).map(|r| format!("{r}^{{commit}}")).collect();
        let mut found = self.cat_file(&asked, true)?.into_iter();

        Ok(revs
            .iter()
            .map(
                |r| {
                    if hex(r) { found.next().flatten().map(|h| String::from_utf8_lossy(&h).into_owned()) } else { None }
                },
            )
            .collect())
    }

    /// For each of `ancestors`, which of `commits` (full hashes) have it in
    /// their history: one walk, parents before children, each commit
    /// containing what its parents contain.
    pub fn containing(&self, commits: &[&str], ancestors: &[&str]) -> Result<Vec<Vec<bool>>, SourceError> {
        let mut reach: HashMap<&str, Vec<bool>> = HashMap::new();
        let out = if commits.is_empty() || ancestors.is_empty() {
            String::new()
        } else {
            let mut args = vec!["rev-list", "--topo-order", "--reverse", "--parents"];
            args.extend(commits);

            self.stdout(&args)?
        };

        for line in out.lines() {
            let mut ids = line.split(' ');
            let c = ids.next().unwrap_or("");
            let mut r: Vec<bool> = ancestors.iter().map(|a| *a == c).collect();
            for p in ids.filter_map(|p| reach.get(p)) {
                r.iter_mut().zip(p).for_each(|(x, y)| *x |= *y);
            }

            reach.insert(c, r);
        }

        Ok((0..ancestors.len()).map(|i| commits.iter().map(|c| reach.get(c).is_some_and(|r| r[i])).collect()).collect())
    }

    /// `(commit, date, blob)`, first-parent, oldest first, for commits touching `path`,
    /// and the file's blob there (None where the commit deleted it).
    pub fn history(&self, r: &str, path: &str) -> Result<Vec<(String, String, Option<String>)>, SourceError> {
        let out = self.stdout(&[
            "log",
            "--first-parent",
            "--reverse",
            "--root",
            "--raw",
            "--no-abbrev",
            "--format=%H%x09%cI",
            r,
            "--",
            path,
        ])?;
        let mut res: Vec<(String, String, Option<String>)> = Vec::new();

        for line in out.lines().filter(|l| !l.is_empty()) {
            if let Some(raw) = line.strip_prefix(':') {
                // `:<mode> <mode> <old> <new> <status>\t<path>`
                let blob = raw.split(' ').nth(3).filter(|b| b.bytes().any(|c| c != b'0'));
                if let Some(last) = res.last_mut() {
                    last.2 = blob.map(str::to_string);
                }
            } else {
                let (h, d) = line.split_once('\t').unwrap_or((line, ""));
                let d = utc(d).ok_or_else(|| SourceError(format!("git log gave a bad date in {}: {d}", self.name)))?;
                res.push((h.to_string(), d, None));
            }
        }

        Ok(res)
    }

    /// `{pull request: the first-parent commit that merged it}` on `r`, from
    /// "Merge pull request #N" or a trailing "(#N)" in the subject.
    pub fn pr_commits(&self, r: &str) -> Result<HashMap<i64, String>, SourceError> {
        let mut res = HashMap::new();

        for line in self.stdout(&["log", "--first-parent", "--format=%H%x09%s", r])?.lines() {
            let (h, subj) = line.split_once('\t').unwrap_or((line, ""));
            if let Some(n) = PR_RE.captures(subj).and_then(|m| m.get(1).or(m.get(2))?.as_str().parse().ok()) {
                res.entry(n).or_insert_with(|| h.to_string());
            }
        }

        Ok(res)
    }
}
