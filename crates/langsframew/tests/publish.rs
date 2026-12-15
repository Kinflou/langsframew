//! The publish commit names the branch the report was measured on, which is
//! `master` in some repositories: never a fixed `main`.

use langsframew::publish::Git;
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
    let (commit, published) = git.build(None, &[report.to_path_buf()], None).unwrap();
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
