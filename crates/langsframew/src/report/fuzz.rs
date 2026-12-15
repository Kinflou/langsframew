//! Turns a cargo-fuzz workflow's logs into a `fuzz` report (DATA.md, kind
//! `fuzz`). Each job writes a fragment, and the report job combines them.
//!
//! `target` reads libFuzzer's `-print_final_stats=1` lines and its
//! `Done N runs in S second(s)` line. libFuzzer prints the stats on a crash
//! too, but not `Done`, so the step's wall-clock time stands in for the
//! seconds then. In fork mode (`-fork=N`) the parent prints neither: its
//! `#N: cov: ...` status lines carry the executions summed over every child,
//! and `INFO: exiting: CODE time: Ss` the seconds. The child logs it echoes
//! on a crash have `stat::` lines of their own, so fork lines win when there
//! are any. A log with no stats (the target didn't build or start) gives a
//! fragment with `error` set and the numbers null. `proptest` reads the test
//! harness's `test NAME ... ok` lines.

use super::Result;
use crate::py::{Num, group_int, obj};
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static STAT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^stat::(\w+):\s+(\d+)\s*$").unwrap());
static DONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^Done (\d+) runs in (\d+) second\(s\)\s*$").unwrap());
static FORK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^#(\d+): cov: \d+ ft: \d+ corp: \d+ exec/s:? \d+").unwrap());
static FORK_EXIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^INFO: exiting: -?\d+ time: (\d+)s\s*$").unwrap());
static TEST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^test (\S+) \.\.\. (ok|FAILED|ignored)\s*$").unwrap());
/// What libFuzzer names the inputs it saves on a finding.
const FINDING: [&str; 5] = ["crash-", "leak-", "timeout-", "oom-", "slow-unit-"];

fn files(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_file()).collect()
}

fn read_log(log: &Path) -> String {
    std::fs::read(log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

fn int(s: &str) -> Value {
    s.parse::<u64>().map_or(Value::Null, Value::from)
}

pub struct Target<'a> {
    pub name: &'a str,
    pub log: &'a Path,
    pub corpus: &'a Path,
    pub artifacts: &'a Path,
    pub wall_seconds: i64,
    pub toolchain: &'a str,
    pub out: &'a Path,
}

pub fn target(a: &Target) -> Result<()> {
    let log = read_log(a.log);
    let mut stats: Map<String, Value> = Map::new();
    for m in STAT.captures_iter(&log) {
        stats.insert(m[1].to_string(), int(&m[2]));
    }
    let done: Vec<_> = DONE.captures_iter(&log).collect();
    let fork: Vec<_> = FORK.captures_iter(&log).collect();
    let fork_exit: Vec<_> = FORK_EXIT.captures_iter(&log).collect();
    let seconds = if let Some(last) = fork.last() {
        stats.insert("number_of_executed_units".into(), int(&last[1]));
        fork_exit.last().map_or(Value::from(a.wall_seconds), |m| int(&m[1]))
    } else if let Some(d) = done.last() {
        int(&d[2])
    } else if !stats.is_empty() {
        Value::from(a.wall_seconds)
    } else {
        Value::Null
    };
    let findings = files(a.artifacts)
        .iter()
        .filter(|p| {
            p.file_name().map(|n| n.to_string_lossy()).is_some_and(|n| FINDING.iter().any(|f| n.starts_with(f)))
        })
        .count();
    let mut fragment = obj([
        ("target", a.name.into()),
        ("toolchain", a.toolchain.into()),
        ("seconds", seconds),
        ("executions", stats.get("number_of_executed_units").cloned().unwrap_or(Value::Null)),
        ("corpus", files(a.corpus).len().into()),
        ("findings", findings.into()),
    ]);
    if !stats.contains_key("number_of_executed_units") {
        fragment["error"] = "libFuzzer printed no final stats: the target didn't run".into();
    }
    super::write(a.out, &fragment, false)
}

pub fn proptest(log: &Path, cases: i64, out: &Path) -> Result<()> {
    let log = read_log(log);
    let mut properties: BTreeMap<String, &str> = BTreeMap::new();
    for m in TEST.captures_iter(&log) {
        let v = match &m[2] {
            "ok" => "pass",
            "FAILED" => "fail",
            _ => continue,
        };
        properties.insert(m[1].to_string(), v);
    }
    let empty = properties.is_empty();
    let props: Map<String, Value> = properties.into_iter().map(|(k, v)| (k, v.into())).collect();
    let mut fragment = obj([("cases", cases.into()), ("properties", Value::Object(props))]);
    if empty {
        fragment["error"] = "the test harness reported no properties: the tests didn't run".into();
    }
    super::write(out, &fragment, false)
}

/// Every `*.json` under `dir`, in pathlib's order (by path components).
fn json_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.filter_map(|e| e.ok()) {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "json") && p.is_file() {
                out.push(p);
            }
        }
    }
    out.sort_by(|a, b| a.components().cmp(b.components()));
    out
}

pub struct Combine<'a> {
    pub commit: &'a str,
    pub run: &'a str,
    pub date: Option<&'a str>,
    pub fragments: &'a Path,
    pub expect: &'a [String],
    pub report: &'a Path,
    pub markdown: Option<&'a Path>,
    pub subject: Option<&'a str>,
}

pub fn combine(a: &Combine) -> Result<()> {
    let mut targets: BTreeMap<String, Value> = BTreeMap::new();
    let mut prop = Value::Null;
    let mut toolchains: BTreeSet<String> = BTreeSet::new();
    for path in json_files(a.fragments) {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut data: Map<String, Value> = match serde_json::from_str(&text) {
            Ok(Value::Object(m)) => m,
            _ => return Err(format!("{}: not a fragment", path.display())),
        };
        if let Some(name) = data.shift_remove("target") {
            if let Some(t) = data.shift_remove("toolchain") {
                toolchains.insert(crate::py::py_str(&t));
            }
            targets.insert(crate::py::py_str(&name), Value::Object(data));
        } else if data.contains_key("properties") {
            prop = Value::Object(data);
        }
    }
    if targets.is_empty() {
        return Err(format!("no target fragments under {}", a.fragments.display()));
    }
    for name in a.expect {
        targets.entry(name.clone()).or_insert_with(|| {
            obj([
                ("seconds", Value::Null),
                ("executions", Value::Null),
                ("corpus", Value::Null),
                ("findings", Value::Null),
                ("error", "the job left no fragment".into()),
            ])
        });
    }
    let date = a.date.map_or_else(|| chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(), str::to_string);
    let mut report = Map::new();
    if let Some(s) = a.subject.filter(|s| !s.is_empty()) {
        report.insert("runtime".into(), s.into());
    }
    report.insert("commit".into(), a.commit.into());
    report.insert("toolchain".into(), toolchains.into_iter().collect::<Vec<_>>().join(" / ").into());
    report.insert("date".into(), date.into());
    report.insert("run".into(), a.run.into());
    report.insert("targets".into(), Value::Object(targets.into_iter().collect()));
    report.insert("proptest".into(), prop);
    let report = Value::Object(report);
    super::write(a.report, &report, false)?;
    if let Some(md) = a.markdown {
        std::fs::write(md, markdown(&report)).map_err(|e| format!("{}: {e}", md.display()))?;
    }
    Ok(())
}

fn number(n: &Value) -> String {
    match Num::of(n) {
        None if n.is_null() => "—".into(),
        Some(Num::Int(i)) => group_int(i),
        _ => crate::py::py_str(n),
    }
}

pub fn markdown(report: &Value) -> String {
    let commit = report["commit"].as_str().unwrap_or("");
    let mut lines = vec![
        "## Fuzzing".to_string(),
        String::new(),
        format!(
            "Commit `{}`, `{}`, {}.",
            crate::py::prefix(commit, 12),
            report["toolchain"].as_str().unwrap_or(""),
            report["date"].as_str().unwrap_or("")
        ),
        String::new(),
        "| Target | Seconds | Executions | Corpus | Findings |".into(),
        "|---|---:|---:|---:|---:|".into(),
    ];
    for (name, t) in report["targets"].as_object().into_iter().flatten() {
        let mut findings = number(&t["findings"]);
        if let Some(e) = t.get("error").filter(|e| crate::py::truthy(e)) {
            findings = format!("{findings} ({})", crate::py::py_str(e));
        }
        lines.push(format!(
            "| `{name}` | {} | {} | {} | {findings} |",
            number(&t["seconds"]),
            number(&t["executions"]),
            number(&t["corpus"])
        ));
    }
    lines.push(String::new());
    let prop = &report["proptest"];
    if prop.is_null() {
        lines.push("No property tests in this run.".into());
    } else {
        lines.push(format!("Property tests at {} cases each:", number(&prop["cases"])));
        lines.push(String::new());
        for (name, verdict) in prop["properties"].as_object().into_iter().flatten() {
            lines.push(format!("- `{name}`: {}", crate::py::py_str(verdict)));
        }
        if let Some(e) = prop.get("error").filter(|e| crate::py::truthy(e)) {
            lines.push(format!("- {}", crate::py::py_str(e)));
        }
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SINGLE: &str = "INFO: Seed: 1
#1000 DONE cov: 10 ft: 20 corp: 5/100b exec/s: 100 rss: 30Mb
Done 1000 runs in 10 second(s)
stat::number_of_executed_units: 1000
stat::average_exec_per_sec:     100
";

    // A fork-mode parent: no `stat::` lines of its own, but a crashed child's
    // log echoed with its own, which must not win.
    const FORK_LOG: &str =
        "#5000: cov: 10 ft: 20 corp: 5 exec/s: 500 oom/timeout/crash: 0/0/0 time: 10s job: 1 dft_time: 0
#9000: cov: 11 ft: 21 corp: 6 exec/s: 450 oom/timeout/crash: 0/0/0 time: 20s job: 2 dft_time: 0
stat::number_of_executed_units: 123
INFO: exiting: 0 time: 21s
";

    fn run_target(d: &Path, name: &str, log: &str) {
        std::fs::write(d.join(format!("{name}.log")), log).unwrap();
        let corpus = d.join("corpus").join(name);
        std::fs::create_dir_all(&corpus).unwrap();
        std::fs::write(corpus.join("a"), "x").unwrap();
        target(&Target {
            name,
            log: &d.join(format!("{name}.log")),
            corpus: &corpus,
            artifacts: &d.join("none"),
            wall_seconds: 99,
            toolchain: "rustc 1.0",
            out: &d.join("stats").join(format!("{name}.json")),
        })
        .unwrap();
    }

    fn read(p: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    }

    #[test]
    fn single_fork_and_combine() {
        let d = tempfile::tempdir().unwrap();
        let d = d.path();
        run_target(d, "one", SINGLE);
        run_target(d, "two", FORK_LOG);
        let expect = ["one", "two", "gone"].map(String::from);
        combine(&Combine {
            commit: "abc",
            run: "http://run",
            date: None,
            fragments: &d.join("stats"),
            expect: &expect,
            report: &d.join("r.json"),
            markdown: Some(&d.join("r.md")),
            subject: None,
        })
        .unwrap();
        let rep = read(&d.join("r.json"));
        assert!(rep.get("runtime").is_none());
        assert_eq!(rep["proptest"], Value::Null);
        assert_eq!(rep["targets"]["one"], json!({"seconds": 10, "executions": 1000, "corpus": 1, "findings": 0}));
        assert_eq!(rep["targets"]["two"], json!({"seconds": 21, "executions": 9000, "corpus": 1, "findings": 0}));
        assert!(rep["targets"]["gone"].get("error").is_some());
        let md = std::fs::read_to_string(d.join("r.md")).unwrap();
        assert!(md.contains("| `one` | 10 | 1,000 | 1 | 0 |"), "{md}");
    }

    #[test]
    fn proptests() {
        let d = tempfile::tempdir().unwrap();
        let d = d.path();
        run_target(d, "one", SINGLE);
        std::fs::write(d.join("p.log"), "test a_prop ... ok\ntest b_prop ... FAILED\ntest c ... ignored\n").unwrap();
        proptest(&d.join("p.log"), 100000, &d.join("stats/proptest.json")).unwrap();
        combine(&Combine {
            commit: "abc",
            run: "r",
            date: None,
            fragments: &d.join("stats"),
            expect: &[],
            report: &d.join("r.json"),
            markdown: None,
            subject: Some("rust"),
        })
        .unwrap();
        let rep = read(&d.join("r.json"));
        assert_eq!(rep["proptest"], json!({"cases": 100000, "properties": {"a_prop": "pass", "b_prop": "fail"}}));
        assert_eq!(rep["targets"].as_object().unwrap().keys().collect::<Vec<_>>(), ["one"]);
        assert_eq!(rep["runtime"], "rust");
    }
}
