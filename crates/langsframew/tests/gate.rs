//! `langsframew gate bench` as a workflow runs it: in the repository's
//! checkout, under GitHub Actions, with the base's files beside it.

use std::path::Path;
use std::process::{Command, Output};

/// The gate on pull request 9, in `dir`, with the head's ledger `ledger`.
fn gate(dir: &Path, ledger: &str) -> Output {
    std::fs::write(dir.join("ledger.yaml"), ledger).unwrap();
    Command::new(env!("CARGO_BIN_EXE_langsframew"))
        .current_dir(dir)
        .args(["gate", "bench", "--pr", "9", "--base", "base.json", "--head", "head.json"])
        .args(["--base-ledger", "base/ledger.yaml", "--ledger"])
        .arg(dir.join("ledger.yaml"))
        .args(["--markdown", "summary.md"])
        .env("GITHUB_ACTIONS", "true")
        .env("GITHUB_WORKSPACE", dir)
        .output()
        .unwrap()
}

#[test]
fn annotations_land_on_the_ledgers_lines() {
    let d = tempfile::tempdir().unwrap();
    let report = |a: i64| format!(r#"{{"benches": {{"a": {{"ir": {a}}}, "b": {{"ir": 100}}}}}}"#);
    std::fs::write(d.path().join("base.json"), report(100)).unwrap();
    std::fs::write(d.path().join("head.json"), report(103)).unwrap();
    std::fs::create_dir(d.path().join("base")).unwrap();
    std::fs::write(d.path().join("base/ledger.yaml"), "limits:\n  instructions: 1\n").unwrap();

    let accept_a = "limits:\n  instructions: 1\naccepted:\n  - pr: 9\n    bench: a\n    metric: instructions\n    \
                    max_percent: 5\n    reason: Validates the header.\n";
    // b didn't grow: its entry fails, on its line (10).
    let accept_b = "  - pr: 9\n    bench: b\n    metric: instructions\n    max_percent: 2\n    reason: Just in case.\n";

    let o = gate(d.path(), &format!("{accept_a}{accept_b}"));
    let (out, err) = (String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert_eq!(o.status.code(), Some(1), "{err}");
    assert!(
        out.contains(
            "::warning file=ledger.yaml,line=5,title=Accepted regression::a (instructions): 100 -> 103 \
             (+3.00%25, accepted up to 5%25): Validates the header."
        ),
        "{out}"
    );
    assert!(
        out.contains(
            "::error file=ledger.yaml,line=10,title=Bench gate::`b` (instructions): accepted, but it didn't grow"
        ),
        "{out}"
    );
    assert!(err.contains("the bench gate fails: 1 problem"), "{err}");
    let md = std::fs::read_to_string(d.path().join("summary.md")).unwrap();
    assert!(md.contains("**The gate fails**: 1 problem, listed below."), "{md}");

    let o = gate(d.path(), accept_a);
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    let md = std::fs::read_to_string(d.path().join("summary.md")).unwrap();
    assert!(md.contains("**The gate passes**, with 1 regression this pull request accepts."), "{md}");
}
