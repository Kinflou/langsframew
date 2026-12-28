//! The publish commit names the branch the report was measured on, which is
//! `master` in some repositories: never a fixed `main`.

use langsframew::publish::Git;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn sh(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

/// A repository on `master` with one commit, and a report measuring it.
fn repo() -> (tempfile::TempDir, PathBuf, String) {
    let d = tempfile::tempdir().unwrap();
    sh(d.path(), &["init", "-q", "-b", "master"]);
    sh(d.path(), &["commit", "-q", "--allow-empty", "-m", "c"]);
    let commit = sh(d.path(), &["rev-parse", "HEAD"]);
    let report = d.path().join("core.fuzz.json");
    std::fs::write(&report, format!("{{\"commit\": \"{commit}\"}}")).unwrap();
    (d, report, commit)
}

/// The subject of the commit built for the report, with `vars` as GitHub's.
fn subject(dir: &Path, report: &Path, vars: &[(&str, &str)]) -> String {
    let vars: HashMap<String, String> = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let git = Git { dir: Some(dir.to_path_buf()), vars };
    let (commit, published) = git.build(None, &[report.to_path_buf()], None, false).unwrap();
    assert_eq!(published, ["core.fuzz.json"]);
    sh(dir, &["log", "-1", "--format=%s", &commit.unwrap()])
}

#[test]
fn the_workflow_branch_names_the_commit() {
    let (d, report, commit) = repo();
    let vars = [("GITHUB_REF", "refs/heads/master"), ("GITHUB_REF_NAME", "master")];
    assert_eq!(subject(d.path(), &report, &vars), format!("Publish core.fuzz.json for master@{}", &commit[..12]));
}

#[test]
fn a_local_run_names_the_checkout_branch() {
    let (d, report, commit) = repo();
    assert_eq!(subject(d.path(), &report, &[]), format!("Publish core.fuzz.json for master@{}", &commit[..12]));
}

#[test]
fn a_pull_request_ref_falls_back_to_the_checkout() {
    let (d, report, commit) = repo();
    sh(d.path(), &["checkout", "-q", "--detach"]);
    let vars = [("GITHUB_REF", "refs/pull/7/merge"), ("GITHUB_REF_NAME", "7/merge")];
    assert_eq!(subject(d.path(), &report, &vars), format!("Publish core.fuzz.json for HEAD@{}", &commit[..12]));
}

/// A dry run against a remote without the branch: it builds the commit and pushes nothing.
#[test]
fn dry_run_pushes_nothing() {
    let (d, report, _) = repo();
    let remote = tempfile::tempdir().unwrap();
    sh(remote.path(), &["init", "-q", "--bare"]);
    sh(d.path(), &["remote", "add", "origin", remote.path().to_str().unwrap()]);
    let o = Command::new(env!("CARGO_BIN_EXE_langsframew"))
        .current_dir(d.path())
        .args(["publish", "--dry-run"])
        .arg(&report)
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{out}{}", String::from_utf8_lossy(&o.stderr));
    assert!(out.contains("reports: not created yet"), "{out}");
    assert!(out.contains("Dry run: not pushing"), "{out}");
    assert_eq!(sh(remote.path(), &["branch", "--list"]), "");
}

/// Publishes on `parent` a claims report at `commit` with these columns, each `(target, state)`:
/// the commit on the branch after it, and the report there.
fn merge(dir: &Path, parent: Option<&str>, commit: &str, columns: &[(&str, &str)]) -> (Option<String>, Value) {
    let subjects: Vec<Value> = columns
        .iter()
        .map(|(t, state)| json!({"name": "clox", "axes": {"target": t}, "claims": {"a": {"state": state}}}))
        .collect();
    let report = dir.join("clox.claims.json");
    std::fs::write(&report, json!({"format": 1, "commit": commit, "subjects": subjects}).to_string()).unwrap();
    let git = Git { dir: Some(dir.to_path_buf()), vars: HashMap::new() };
    let (published, _) = git.build(parent, &[report], None, true).unwrap();
    let tip = published.as_deref().or(parent).unwrap();
    let text = sh(dir, &["show", &format!("{tip}:clox.claims.json")]);
    (published, serde_json::from_str(&text).unwrap())
}

/// A column's target, state and own commit.
type Column<'a> = (&'a str, &'a str, Option<&'a str>);

/// The report's commit, and its columns.
fn columns(report: &Value) -> (&str, Vec<Column<'_>>) {
    let columns = report["subjects"].as_array().unwrap().iter().map(|s| {
        let commit = s.get("commit").map(|c| c.as_str().unwrap());
        (s["axes"]["target"].as_str().unwrap(), s["claims"]["a"]["state"].as_str().unwrap(), commit)
    });
    (report["commit"].as_str().unwrap(), columns.collect())
}

/// A column published alone replaces its own, and the others keep the commit they measured; a
/// late one goes in without taking the report back, and never over a newer one.
#[test]
fn merged_columns_keep_their_commits() {
    let (d, _, old) = repo();
    let dir = d.path();
    sh(dir, &["commit", "-q", "--allow-empty", "-m", "newer"]);
    let new = sh(dir, &["rev-parse", "HEAD"]);
    let (old, new) = (old.as_str(), new.as_str());

    let (first, report) = merge(dir, None, old, &[("mac", "partial")]);
    assert_eq!(columns(&report), (old, vec![("mac", "partial", None)]));

    let (second, report) = merge(dir, first.as_deref(), new, &[("x86", "supported")]);
    assert_eq!(columns(&report), (new, vec![("mac", "partial", Some(old)), ("x86", "supported", None)]));

    // Late, from the older commit: `arm` is new, and `x86` is older than the published one.
    let (third, report) = merge(dir, second.as_deref(), old, &[("arm", "supported"), ("x86", "partial")]);
    assert_eq!(
        columns(&report),
        (new, vec![("arm", "supported", Some(old)), ("mac", "partial", Some(old)), ("x86", "supported", None)])
    );

    // Nothing in it is new.
    assert_eq!(merge(dir, third.as_deref(), old, &[("x86", "partial")]).0, None);

    // The last to catch up loses its mark.
    let (_, report) = merge(dir, third.as_deref(), new, &[("mac", "supported")]);
    assert_eq!(
        columns(&report),
        (new, vec![("arm", "supported", Some(old)), ("mac", "supported", None), ("x86", "supported", None)])
    );
}

/// Only claims have columns to merge.
#[test]
fn only_claims_merge() {
    let (d, report, _) = repo();
    let git = Git { dir: Some(d.path().to_path_buf()), vars: HashMap::new() };
    assert!(git.build(None, &[report], None, true).unwrap_err().contains("only claims merge"));
}

/// Publishes a report to `remote` without waiting between attempts: the result, and the pauses
/// there would have been, each by the failures in a row before it.
#[cfg(unix)]
fn publish(dir: &Path, report: &Path, remote: &Path) -> (langsframew::Result<()>, Vec<u64>) {
    sh(remote, &["init", "-q", "--bare"]);
    sh(dir, &["remote", "add", "origin", remote.to_str().unwrap()]);
    let git = Git { dir: Some(dir.to_path_buf()), vars: HashMap::new() };
    let pauses = std::cell::RefCell::new(Vec::new());
    let pause = |failed| {
        pauses.borrow_mut().push(failed);
        std::time::Duration::ZERO
    };
    let result = langsframew::publish::publish(&git, &[report.to_path_buf()], "reports", None, false, false, pause);
    (result, pauses.into_inner())
}

#[cfg(unix)]
fn hook(path: PathBuf, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Twenty other publishes, each landing between this one's fetch and its push.
#[cfg(unix)]
#[test]
fn a_lost_race_is_retried_however_often() {
    let (d, report, _) = repo();
    let remote = tempfile::tempdir().unwrap();
    let r = remote.path().display();
    hook(
        d.path().join(".git/hooks/pre-push"),
        &format!(
            r#"unset GIT_DIR
cd "{r}" || exit 1
export GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@example.invalid GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@example.invalid
n=$(git rev-list --count reports 2>/dev/null || echo 0)
[ "$n" -lt 20 ] || exit 0
tree=$(git mktree </dev/null)
git update-ref refs/heads/reports "$(git commit-tree -m "other $n" $(git rev-parse -q --verify reports | sed 's/^/-p /') "$tree")""#
        ),
    );
    let (result, pauses) = publish(d.path(), &report, remote.path());
    result.unwrap();
    assert_eq!(pauses, [1; 20]);
    assert_eq!(sh(remote.path(), &["rev-list", "--count", "reports"]), "21");
    assert_eq!(sh(remote.path(), &["ls-tree", "--name-only", "reports"]), "core.fuzz.json");
}

/// A push refused with no other publish on the branch, as without write access.
#[cfg(unix)]
#[test]
fn a_refused_push_is_given_up_on() {
    let (d, report, _) = repo();
    let remote = tempfile::tempdir().unwrap();
    hook(remote.path().join("hooks/pre-receive"), "echo no write access; exit 1");
    let (result, pauses) = publish(d.path(), &report, remote.path());
    let error = result.unwrap_err();
    assert!(error.contains("no write access"), "{error}");
    assert_eq!(pauses, [1, 2, 3, 4, 5, 6, 7]);
}

/// The step's output says whether there is something new on the branch, for what starts the site's build.
#[test]
fn a_publish_says_that_it_published() {
    let (d, report, _) = repo();
    let remote = tempfile::tempdir().unwrap();
    sh(remote.path(), &["init", "-q", "--bare"]);
    sh(d.path(), &["remote", "add", "origin", remote.path().to_str().unwrap()]);
    let output = d.path().join("output");
    let vars = HashMap::from([("GITHUB_OUTPUT".to_string(), output.display().to_string())]);
    let git = Git { dir: Some(d.path().to_path_buf()), vars };
    let published = |dry_run| {
        std::fs::write(&output, "before=1\n").unwrap();
        let pause = |_| std::time::Duration::ZERO;
        let reports = std::slice::from_ref(&report);
        langsframew::publish::publish(&git, reports, "reports", None, false, dry_run, pause).unwrap();
        std::fs::read_to_string(&output).unwrap()
    };
    assert_eq!(published(true), "before=1\n");
    assert_eq!(published(false), "before=1\npublished=true\n");
    assert_eq!(published(false), "before=1\n"); // the branch has it already
}
