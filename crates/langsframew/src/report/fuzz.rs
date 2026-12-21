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
//!
//! A target's file goes in its fragment, and `combine` puts it in the
//! report's `sources` (DATA.md "Locations"): the one given, or else the one
//! file git tracks at cargo-fuzz's `**/fuzz_targets/<target>.rs`. A
//! property's is the one line in git's `.rs` files declaring `fn <name>`, its
//! name's last segment.

use super::Result;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static STAT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^stat::number_of_executed_units:\s+(\d+)\s*$").unwrap());
static DONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^Done \d+ runs in (\d+) second\(s\)\s*$").unwrap());
static FORK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^#(\d+): cov: \d+ ft: \d+ corp: \d+ exec/s:? \d+").unwrap());
static FORK_EXIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^INFO: exiting: -?\d+ time: (\d+)s\s*$").unwrap());
static TEST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^test (\S+) \.\.\. (ok|FAILED)\s*$").unwrap());
/// What libFuzzer names the inputs it saves on a finding.
const FINDING: [&str; 5] = ["crash-", "leak-", "timeout-", "oom-", "slow-unit-"];

/// The files directly in `dir` (none if it doesn't exist).
fn files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect()
}

fn read_log(log: &Path) -> String {
    std::fs::read(log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

/// The last match's first group, as a number.
fn last(re: &Regex, log: &str) -> Option<u64> {
    re.captures_iter(log).last()?[1].parse().ok()
}

pub struct Target<'a> {
    pub name: &'a str,
    pub log: &'a Path,
    pub corpus: &'a Path,
    pub artifacts: &'a Path,
    pub wall_seconds: u64,
    pub toolchain: &'a str,
    /// The target's file, from the repository's root; found when not given.
    pub source: Option<&'a str>,
    pub out: &'a Path,
}

/// git's output in `dir`, when it succeeds.
fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git").arg("-C").arg(dir).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8(out.stdout).ok()).flatten()
}

/// The one file git tracks, under `dir`, at `**/fuzz_targets/<name>.rs`, from
/// the repository's root; none when there isn't exactly one (or no git).
fn tracked(dir: &Path, name: &str) -> Option<String> {
    let text = git(dir, &["ls-files", "--full-name", "-z", "--", &format!(":(glob)**/fuzz_targets/{name}.rs")])?;
    match text.split('\0').filter(|p| !p.is_empty()).collect::<Vec<_>>()[..] {
        [one] => Some(one.to_string()),
        _ => None,
    }
}

/// The one line, under `dir`, in a `.rs` file git tracks, declaring the test
/// `fn` named by `test`'s last segment: `{ path, span }` from the repository's
/// root; none when there isn't exactly one.
fn declared(dir: &Path, test: &str) -> Option<Value> {
    let name = test.rsplit("::").next()?;
    let pattern = format!("fn[[:space:]]+{}", regex::escape(name));
    let text = git(dir, &["grep", "-n", "-z", "-w", "-E", "--full-name", "-e", &pattern, "--", "*.rs"])?;
    match text.lines().collect::<Vec<_>>()[..] {
        [one] => {
            let mut f = one.split('\0');
            let (path, line) = (f.next()?, f.next()?.parse::<u64>().ok()?);
            Some(json!({"path": path, "span": [line, line]}))
        }
        _ => None,
    }
}

pub fn target(a: &Target) -> Result<()> {
    let log = read_log(a.log);
    let (executions, seconds) = match last(&FORK, &log) {
        Some(n) => (Some(n), Some(last(&FORK_EXIT, &log).unwrap_or(a.wall_seconds))),
        None => {
            let n = last(&STAT, &log);
            (n, last(&DONE, &log).or(n.map(|_| a.wall_seconds)))
        }
    };
    let findings = files(a.artifacts)
        .iter()
        .filter(|p| p.file_name().is_some_and(|n| FINDING.iter().any(|f| n.to_string_lossy().starts_with(f))))
        .count();
    let mut fragment = json!({"target": a.name, "toolchain": a.toolchain, "seconds": seconds, "executions": executions,
                              "corpus": files(a.corpus).len(), "findings": findings});
    if executions.is_none() {
        fragment["error"] = "libFuzzer printed no final stats: the target didn't run".into();
    }
    if let Some(path) = a.source.map(str::to_string).or_else(|| tracked(Path::new("."), a.name)) {
        fragment["source"] = path.into();
    }
    super::write(a.out, &fragment)
}

pub fn proptest(log: &Path, cases: u64, out: &Path) -> Result<()> {
    let log = read_log(log);
    let properties: Map<String, Value> = TEST
        .captures_iter(&log)
        .map(|m| (m[1].to_string(), json!(if &m[2] == "ok" { "pass" } else { "fail" })))
        .collect();
    let empty = properties.is_empty();
    let sources: Map<String, Value> =
        properties.keys().filter_map(|p| Some((p.clone(), declared(Path::new("."), p)?))).collect();
    let mut fragment = json!({"cases": cases, "properties": properties});
    if empty {
        fragment["error"] = "the test harness reported no properties: the tests didn't run".into();
    }
    if !sources.is_empty() {
        fragment["sources"] = Value::Object(sources);
    }
    super::write(out, &fragment)
}

/// Every `*.json` under `dir`, sorted.
fn json_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for p in std::fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()) {
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "json") {
                out.push(p);
            }
        }
    }
    out.sort();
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
    let mut sources: BTreeMap<String, Value> = BTreeMap::new();
    let mut prop = Value::Null;
    let mut toolchains: Vec<String> = Vec::new();
    for path in json_files(a.fragments) {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let Ok(Value::Object(mut data)) = serde_json::from_str(&text) else {
            return Err(format!("{}: not a fragment", path.display()));
        };
        match data.remove("target") {
            Some(Value::String(name)) => {
                toolchains.extend(data.remove("toolchain").and_then(|t| t.as_str().map(str::to_string)));
                if let Some(path) = data.remove("source") {
                    sources.insert(name.clone(), json!({ "path": path }));
                }
                targets.insert(name, Value::Object(data));
            }
            _ if data.contains_key("properties") => {
                if let Some(Value::Object(s)) = data.remove("sources") {
                    sources.extend(s.into_iter().map(|(p, at)| (format!("proptest/{p}"), at)));
                }
                prop = Value::Object(data)
            }
            _ => {}
        }
    }
    if targets.is_empty() {
        return Err(format!("no target fragments under {}", a.fragments.display()));
    }
    for name in a.expect {
        targets.entry(name.clone()).or_insert_with(|| {
            json!({"seconds": null, "executions": null, "corpus": null, "findings": null, "error": "the job left no fragment"})
        });
    }
    toolchains.sort();
    toolchains.dedup();
    let date = a.date.map_or_else(|| chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(), str::to_string);
    let mut report = json!({"commit": a.commit, "toolchain": toolchains.join(" / "), "date": date, "run": a.run,
                            "targets": targets, "proptest": prop});
    if let Some(s) = a.subject.filter(|s| !s.is_empty()) {
        report["runtime"] = s.into();
    }
    if !sources.is_empty() {
        report["sources"] = json!(sources);
    }
    super::write(a.report, &report)?;
    if let Some(md) = a.markdown {
        std::fs::write(md, markdown(&report)).map_err(|e| format!("{}: {e}", md.display()))?;
    }
    Ok(())
}

/// An integer with thousands separators, or a dash for none.
fn number(n: &Value) -> String {
    let Some(n) = n.as_u64() else { return if n.is_null() { "—".into() } else { n.to_string() } };
    let s = n.to_string();
    s.chars()
        .enumerate()
        .flat_map(|(i, c)| [(i > 0 && (s.len() - i).is_multiple_of(3)).then_some(','), Some(c)])
        .flatten()
        .collect()
}

pub fn markdown(report: &Value) -> String {
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut lines = vec![
        "## Fuzzing".to_string(),
        String::new(),
        format!(
            "Commit `{}`, `{}`, {}.",
            crate::collect::prefix(&s(&report["commit"]), 12),
            s(&report["toolchain"]),
            s(&report["date"])
        ),
        String::new(),
        "| Target | Seconds | Executions | Corpus | Findings |".into(),
        "|---|---:|---:|---:|---:|".into(),
    ];
    for (name, t) in report["targets"].as_object().into_iter().flatten() {
        let error = t["error"].as_str().map_or(String::new(), |e| format!(" ({e})"));
        let row = [&t["seconds"], &t["executions"], &t["corpus"]].map(number).join(" | ");
        lines.push(format!("| `{name}` | {row} | {}{error} |", number(&t["findings"])));
    }
    lines.push(String::new());
    let prop = &report["proptest"];
    if prop.is_null() {
        lines.push("No property tests in this run.".into());
    } else {
        lines.push(format!("Property tests at {} cases each:", number(&prop["cases"])));
        lines.push(String::new());
        lines.extend(prop["properties"].as_object().into_iter().flatten().map(|(n, v)| format!("- `{n}`: {}", s(v))));
        lines.extend(prop["error"].as_str().map(|e| format!("- {e}")));
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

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
        run_target_at(d, name, log, None);
    }

    fn run_target_at(d: &Path, name: &str, log: &str, source: Option<&str>) {
        std::fs::write(d.join(format!("{name}.log")), log).unwrap();
        let corpus = d.join("corpus").join(name);
        std::fs::create_dir_all(&corpus).unwrap();
        std::fs::write(corpus.join("a"), "x").unwrap();
        let (log, out) = (d.join(format!("{name}.log")), d.join("stats").join(format!("{name}.json")));
        let t = Target {
            name,
            log: &log,
            corpus: &corpus,
            artifacts: &d.join("none"),
            wall_seconds: 99,
            toolchain: "rustc 1.0",
            source,
            out: &out,
        };
        target(&t).unwrap();
    }

    fn read(p: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    }

    fn combined(d: &Path, expect: &[String], subject: Option<&str>) -> Value {
        let (fragments, report, md) = (d.join("stats"), d.join("r.json"), d.join("r.md"));
        let c = Combine {
            commit: "abc",
            run: "r",
            date: None,
            fragments: &fragments,
            expect,
            report: &report,
            markdown: Some(&md),
            subject,
        };
        combine(&c).unwrap();
        read(&report)
    }

    #[test]
    fn single_fork_and_combine() {
        let d = tempfile::tempdir().unwrap();
        run_target(d.path(), "one", SINGLE);
        run_target(d.path(), "two", FORK_LOG);
        let rep = combined(d.path(), &["one", "two", "gone"].map(String::from), None);
        assert!(rep.get("runtime").is_none());
        assert_eq!(rep["proptest"], Value::Null);
        assert_eq!(rep["targets"]["one"], json!({"seconds": 10, "executions": 1000, "corpus": 1, "findings": 0}));
        assert_eq!(rep["targets"]["two"], json!({"seconds": 21, "executions": 9000, "corpus": 1, "findings": 0}));
        assert!(rep["targets"]["gone"].get("error").is_some());
        let md = std::fs::read_to_string(d.path().join("r.md")).unwrap();
        assert!(md.contains("| `one` | 10 | 1,000 | 1 | 0 |"), "{md}");
        assert!(md.contains("| `gone` | — | — | — | — (the job left no fragment) |"), "{md}");
    }

    #[test]
    fn proptests() {
        let d = tempfile::tempdir().unwrap();
        run_target(d.path(), "one", SINGLE);
        std::fs::write(d.path().join("p.log"), "test a_prop ... ok\ntest b_prop ... FAILED\ntest c ... ignored\n")
            .unwrap();
        proptest(&d.path().join("p.log"), 100000, &d.path().join("stats/proptest.json")).unwrap();
        let rep = combined(d.path(), &[], Some("rust"));
        assert_eq!(rep["proptest"], json!({"cases": 100000, "properties": {"a_prop": "pass", "b_prop": "fail"}}));
        assert_eq!(rep["targets"].as_object().unwrap().keys().collect::<Vec<_>>(), ["one"]);
        assert_eq!(rep["runtime"], "rust");
        assert!(rep.get("sources").is_none());
        let mut f = read(&d.path().join("stats/proptest.json"));
        f["sources"] = json!({"a_prop": {"path": "p.rs", "span": [3, 3]}});
        std::fs::write(d.path().join("stats/proptest.json"), f.to_string()).unwrap();
        let rep = combined(d.path(), &[], None);
        assert_eq!(rep["sources"], json!({"proptest/a_prop": {"path": "p.rs", "span": [3, 3]}}));
        assert!(rep["proptest"].get("sources").is_none());
    }

    #[test]
    fn sources() {
        let d = tempfile::tempdir().unwrap();
        run_target_at(d.path(), "one", SINGLE, Some("core/fuzz/fuzz_targets/one.rs"));
        run_target(d.path(), "two", SINGLE);
        let rep = combined(d.path(), &[], None);
        assert_eq!(rep["sources"], json!({"one": {"path": "core/fuzz/fuzz_targets/one.rs"}}));
        assert!(rep["targets"]["one"].get("source").is_none());
        // Found by cargo-fuzz's layout when git tracks exactly one such file.
        let repo = d.path().join("repo");
        let git = |args: &[&str]| {
            assert!(std::process::Command::new("git").arg("-C").arg(&repo).args(args).status().unwrap().success())
        };
        std::fs::create_dir_all(repo.join("a/fuzz/fuzz_targets")).unwrap();
        std::fs::write(repo.join("a/fuzz/fuzz_targets/decode.rs"), "").unwrap();
        std::fs::write(repo.join("a/fuzz/fuzz_targets/twice.rs"), "").unwrap();
        std::fs::create_dir_all(repo.join("b/fuzz_targets")).unwrap();
        std::fs::write(repo.join("b/fuzz_targets/twice.rs"), "").unwrap();
        git(&["init", "-q"]);
        git(&["add", "-A"]);
        assert_eq!(tracked(&repo.join("a"), "decode").as_deref(), Some("a/fuzz/fuzz_targets/decode.rs"));
        assert_eq!(tracked(&repo, "twice"), None);
        assert_eq!(tracked(&repo, "nope"), None);
        // A property by the one `fn` declaring its name's last segment.
        std::fs::write(repo.join("a/props.rs"), "use x;\n\n#[test]\nfn  roundtrip(v in any::<u8>()) {}\nfn dup() {}\n")
            .unwrap();
        std::fs::write(repo.join("b/props.rs"), "fn dup() {}\nfn roundtrip_more() {}\n").unwrap();
        git(&["add", "-A"]);
        assert_eq!(declared(&repo, "props::roundtrip"), Some(json!({"path": "a/props.rs", "span": [4, 4]})));
        assert_eq!(declared(&repo.join("b"), "dup"), Some(json!({"path": "b/props.rs", "span": [1, 1]})));
        assert_eq!(declared(&repo, "dup"), None);
        assert_eq!(declared(&repo, "nope"), None);
    }

    #[test]
    fn no_stats_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        run_target(d.path(), "one", "INFO: Seed: 1\n");
        let f = read(&d.path().join("stats/one.json"));
        assert_eq!((&f["executions"], &f["seconds"]), (&Value::Null, &Value::Null));
        assert!(f["error"].is_string());
    }
}
