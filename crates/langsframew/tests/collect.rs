//! The collector against a real repository: main (tag v0.1.0, later
//! commits) and reports (bench, fuzz, wire, a report measuring a missing
//! commit), cloned so origin/* refs exist.

use langsframew::collect::{self, Options, SourceError};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const TAG: &str = r"^v(?P<version>\d+\.\d+\.\d+(?:[-+].*)?)$";

fn git(cwd: &Path, args: &[&str], date: Option<&str>) -> String {
    let mut c = Command::new("git");
    c.arg("-C").arg(cwd).args(args);
    for (k, v) in [
        ("GIT_AUTHOR_NAME", "t"),
        ("GIT_AUTHOR_EMAIL", "t@example.invalid"),
        ("GIT_COMMITTER_NAME", "t"),
        ("GIT_COMMITTER_EMAIL", "t@example.invalid"),
    ] {
        c.env(k, v);
    }
    if let Some(d) = date {
        c.env("GIT_AUTHOR_DATE", d).env("GIT_COMMITTER_DATE", d);
    }
    let o = c.output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

fn commit(cwd: &Path, files: &[(&str, String)], msg: &str, date: &str) -> String {
    for (rel, content) in files {
        let f = cwd.join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, content).unwrap();
    }
    git(cwd, &["add", "-A"], None);
    git(cwd, &["commit", "-q", "-m", msg], Some(date));
    git(cwd, &["rev-parse", "HEAD"], None)
}

fn bench(c: &str, ir: &[(&str, i64)]) -> String {
    let benches: serde_json::Map<String, Value> = ir.iter().map(|(k, v)| (k.to_string(), json!({"ir": v}))).collect();
    json!({"runtime": "rust", "commit": c, "toolchain": "rustc 1.0", "metric": "instructions", "benches": benches})
        .to_string()
}

fn claims(c: &str, subj: Value) -> String {
    json!({"format": 1, "commit": c, "run": null, "toolchain": "t",
           "subjects": [{"name": "clox", "axes": {"target": "x86"}, "claims": subj}]})
    .to_string()
}

const CATALOG: &str = "
project: lox
ladder:
  - id: behaviour
    levels: [builds, passes, {id: fuzzed, by: fuzz}]
feature:
  - id: closures
    title: Closures
    ladder: behaviour
    requires: passes
  - id: classes
    ladder: behaviour
    requires: passes
  - id: strings
    ladder: behaviour
  - id: maps
    ladder: behaviour
    requires: fuzzed
";

const LEDGER: &str = "
limits:
  instructions: 1
accepted:
  - pr: 5
    bench: a/b/16
    metric: instructions
    max_percent: 2.5
    reason: 'be right (#4)'
removed:
  - pr: 99
    bench: solo
    renamed_to: solo2
    reason: renamed
";

/// More of a sources file's `source` list.
const NEW_SOURCES: &str = "
  - id: size
    kind: size
    title: Size
    repo: r
    branch: reports
    path: x.size.json
  - id: compile
    kind: compile
    title: Compile
    repo: r
    branch: reports
    path: x.compile.json
  - id: cov
    kind: coverage
    title: Coverage
    repo: r
    branch: reports
    path: x.coverage.json
  - id: ci
    kind: ci
    title: CI
    repo: r
";

struct Fixture {
    root: PathBuf,
    clone: PathBuf,
    c: Vec<String>,
    r1: String,
}

fn fixture() -> &'static Fixture {
    static F: OnceLock<Fixture> = OnceLock::new();
    F.get_or_init(|| {
        let root = tempfile::tempdir().unwrap().keep();
        let w = root.join("work");
        std::fs::create_dir(&w).unwrap();
        git(&w, &["init", "-q", "-b", "main"], None);
        let features = json!({"project": "lox", "features": [{"id": "envelope", "title": "Envelope", "description": "d1"},
                                            {"id": "handshake", "title": "Handshake", "description": "d2"}]});
        let c1 = commit(
            &w,
            &[("src.txt", "1".into()), ("features.json", features.to_string()), ("tests/a.lox", "print 1;\nprint 2;\n".into())],
            "c1",
            "2026-01-01T10:00:00+00:00",
        );
        let wire = |s: Value| json!({"subjects": [{"name": "rust", "claims": s}]}).to_string();
        let c2 = commit(
            &w,
            &[
                ("src.txt", "2".into()),
                ("wire.json", wire(json!({"envelope": {"state": "supported", "proven_by": ["b", "a"]}}))),
                ("ledger.yaml", "limits: {instructions: 5}\n".into()),
            ],
            "c2",
            "2026-01-02T10:00:00+00:00",
        );
        git(&w, &["tag", "v0.1.0"], Some("2026-01-03T10:00:00+00:00"));
        // The bench ledger's limits by version: none at c1, 5% at c2, 4% (and a misspelt metric) at
        // c3; at c4 it doesn't parse.
        let c3 = commit(
            &w,
            &[("src.txt", "3".into()), ("ledger.yaml", "limits: {instructions: 4, instruction: 1}\n".into())],
            "c3 (#5)",
            "2026-01-04T10:00:00+00:00",
        );
        let c4 = commit(
            &w,
            &[("src.txt", "4".into()), ("ledger.yaml", "limits: {instructions: -1}\n".into())],
            "c4",
            "2026-01-05T10:00:00+00:00",
        );
        commit(
            &w,
            &[(
                "wire.json",
                wire(json!({"envelope": {"state": "partial", "proven_by": ["a"], "note": "n"},
                            "handshake": {"state": "ignored", "failing": ["z", "y"]}})),
            )],
            "wire2",
            "2026-01-06T12:00:00+00:00",
        );
        let claims_ledger = format!(
            "acknowledged:\n  - {{subject: 'clox[target=x86]', feature: closures, pr: 5, reason: claimed too early}}\n  \
             - {{subject: 'clox[target=x86]', feature: strings, commit: '{}'}}\n",
            "f".repeat(40)
        );
        commit(
            &w,
            &[
                ("ledger.yaml", LEDGER.into()),
                ("catalog.yaml", CATALOG.into()),
                ("claims-ledger.yaml", claims_ledger),
                ("suite/tests.json", json!(["t/a", "t/b", "u/c"]).to_string()),
                (
                    "suite/catalog.yaml",
                    "project: lox\nsuite: suite/tests.json\nfeature:\n  - id: strings\n    tests: [t/*]\n    since: '0.1.0'\n  \
                     - id: maps\n    since: unreleased\n    replaces: [dicts]\n  - id: sets\n    since: unreleased\n"
                        .into(),
                ),
                ("suite/since.yaml", "project: lox\nfeature:\n  - id: strings\n    since: '9.9'\n".into()),
                ("suite/rename.yaml", "project: lox\nfeature:\n  - id: closures2\n    replaces: [closures]\n  - id: strings\n".into()),
                ("suite/clash.yaml", "project: lox\nfeature:\n  - id: strings\n    replaces: [closures]\n".into()),
                ("suite/no-suite.yaml", "project: lox\nsuite: suite/nope.json\nfeature:\n  - id: strings\n".into()),
                ("suite/other.yaml", "project: other\nfeature:\n  - id: strings\n".into()),
                ("suite/anonymous.yaml", "feature:\n  - id: strings\n".into()),
                (
                    "suite/parts.yaml",
                    "project: lox\nfeature:\n  - id: core\n  - id: core/closures\n    parent: core\n    replaces: [closures]\n  \
                     - id: core/strings\n    parent: core\n    replaces: [strings]\n  \
                     - id: core/classes\n    parent: core\n    optional: true\n    replaces: [classes]\n"
                        .into(),
                ),
                ("suite/orphan.yaml", "project: lox\nfeature:\n  - id: core/closures\n    parent: core\n".into()),
                (
                    "suite/roles.yaml",
                    "project: lox\nfeature: [{id: closures}, {id: classes}, {id: strings}, {id: maps}]\n\
                     role: [{id: core, title: Core, features: [cl*], replaces: [kernel]}]\n"
                        .into(),
                ),
                (
                    "suite/bad-role.yaml",
                    "project: lox\nfeature: [{id: closures}]\nrole: [{id: kernel, features: [nope]}]\n".into(),
                ),
                ("suite/catalog.toml", "project = \"lox\"\n".into()),
            ],
            "Merge pull request #6 from x/ledger",
            "2026-01-06T13:00:00+00:00",
        );
        git(&w, &["checkout", "-q", "--orphan", "reports"], None);
        git(&w, &["rm", "-rqf", "."], None);
        let b = "rust.bench.json";
        let r1 = commit(&w, &[(b, bench(&c1, &[("a/b/16", 10), ("a/b/256", 20), ("solo", 5)]))], "r1", "2026-01-02T08:00:00+00:00");
        commit(&w, &[(b, bench(&c2, &[("a/b/16", 11), ("a/b/256", 21)]))], "r2", "2026-01-03T08:00:00+00:00");
        commit(&w, &[(b, bench(&c3, &[("a/b/16", 12), ("a/b/256", 22), ("solo", 6)]))], "r3", "2026-01-04T08:00:00+00:00");
        commit(&w, &[(b, bench(&"0".repeat(40), &[("a/b/16", 13), ("a/b/256", 23)]))], "r4", "2026-01-05T08:00:00+00:00");
        // r5 says where its benchmarks are: one with a span, one in another repo (unpinned), one
        // missing, one at a named commit with a span past the file's end
        let mut r5: Value = serde_json::from_str(&bench(&c4, &[("a/b/16", 14), ("a/b/256", 24), ("solo", 7)])).unwrap();
        r5["sources"] = json!({"a/b/16": {"path": "tests/a.lox", "span": [2, 2]},
                               "a/b/256": {"repo": "r2", "path": "features.json"},
                               "solo": {"path": "nope.rs"},
                               "other": {"repo": "r2", "commit": c1, "path": "src.txt", "span": [1, 9]}});
        commit(&w, &[(b, r5.to_string())], "r5", "2026-01-06T08:00:00+00:00");
        let fuzz = json!({"commit": c1, "toolchain": "nightly", "date": "2026-01-02T00:00:00Z", "run": "http://run/1",
            "targets": {"t1": {"seconds": 60, "executions": 100, "corpus": 5, "findings": 0},
                        "t2": {"error": "build failed"}},
            "proptest": {"cases": 1000, "properties": {"p_ok": "pass", "p_bad": "fail"}}});
        commit(&w, &[("rust.fuzz.json", fuzz.to_string())], "f1", "2026-01-02T09:00:00+00:00");
        let s1 = json!({"format": 1, "commit": c1, "toolchain": "rustc 1", "run": "http://run/s1",
                        "artifacts": {"cli/x": {"bytes": 1000, "gzip_bytes": 400}}});
        commit(&w, &[("x.size.json", s1.to_string())], "s1", "2026-01-02T09:10:00+00:00");
        let s2 = json!({"format": 1, "commit": c3, "artifacts": {"cli/x": {"bytes": 900}}});
        commit(&w, &[("x.size.json", s2.to_string())], "s2", "2026-01-04T09:10:00+00:00");
        let k1 = json!({"format": 1, "commit": c1, "runner": "github-hosted", "profile": "release",
                        "total_seconds": 12.5, "units": {"a": {"seconds": 10.0}, "b": {"seconds": 2.5}}});
        commit(&w, &[("x.compile.json", k1.to_string())], "k1", "2026-01-02T09:20:00+00:00");
        let cv1 = json!({"format": 1, "commit": c1, "tool": "llvm-cov",
                         "totals": {"lines": {"covered": 80, "total": 100}, "functions": {"covered": 1, "total": 3}},
                         "units": {"a": {"lines": {"covered": 0, "total": 0}}}});
        commit(&w, &[("x.coverage.json", cv1.to_string())], "cv1", "2026-01-02T09:30:00+00:00");
        let cl1 = claims(&c1, json!({"closures": {"state": "supported", "level": "passes"},
                                     "classes": {"state": "supported", "level": "builds"},
                                     "strings": {"state": "partial", "level": "bogus"}}));
        commit(&w, &[("claims.json", cl1)], "cl1", "2026-01-02T09:40:00+00:00");
        let cl2 = claims(&c3, json!({"closures": {"state": "supported", "level": "builds"},
                                     "classes": {"state": "supported", "level": "fuzzed",
                                                 "fuzzed_by": ["t1", "proptest/p_ok"], "benched_by": ["a/b/16"]},
                                     "strings": {"state": "supported"},
                                     "maps": {"state": "supported", "level": "fuzzed"}}));
        commit(&w, &[("claims.json", cl2)], "cl2", "2026-01-04T09:40:00+00:00");
        let cl3 = claims(&c4, json!({"closures": {"state": "unsupported"}, "strings": {"state": "supported", "level": null},
                                     "classes": {"state": "supported", "level": "fuzzed",
                                                 "fuzzed_by": ["t2", "proptest/p_bad", "nope"]},
                                     "maps": {"state": "supported", "level": "fuzzed", "fuzzed_by": ["t1"]}}));
        // Checked against the one release: features added since are `n/a`, or `premature` when claimed.
        let mut cl3: Value = serde_json::from_str(&cl3).unwrap();
        cl3["against"] = json!("0.1.0");
        commit(&w, &[("claims.json", cl3.to_string())], "cl3", "2026-01-05T09:40:00+00:00");
        // `half` fills a role, by its former id; `whole` names none.
        let half = json!({"name": "half", "role": "kernel",
                          "claims": {"closures": {"state": "supported"}, "maps": {"state": "supported"}}});
        let rl = json!({"commit": c4, "subjects": [half, {"name": "whole", "claims": {}}]});
        commit(&w, &[("roles.json", rl.to_string())], "rl", "2026-01-05T09:50:00+00:00");
        // One commit's columns, each published when it was done; `mac` has only run at c1.
        let on = |targets: &[(&str, Option<&str>)]| -> Vec<Value> {
            let of = |(t, c): &(&str, Option<&str>)| {
                let mut s =
                    json!({"name": "clox", "axes": {"target": t}, "claims": {"closures": {"state": "supported"}}});
                if let Some(c) = c {
                    s["commit"] = json!(c);
                }
                s
            };
            targets.iter().map(of).collect()
        };
        for (n, (at, columns)) in [
            (&c1, on(&[("mac", None)])),
            (&c1, on(&[("mac", None), ("x86", None)])),
            (&c3, on(&[("arm", None), ("mac", Some(&c1)), ("x86", Some(&c1))])),
            (&c3, on(&[("arm", None), ("mac", Some(&c1)), ("x86", None)])),
        ]
        .into_iter()
        .enumerate()
        {
            let report = json!({"commit": at, "subjects": columns}).to_string();
            commit(&w, &[("columns.json", report)], "co", &format!("2026-01-05T10:0{n}:00+00:00"));
        }
        git(&w, &["checkout", "-q", "main"], None);
        let clone = root.join("clone");
        let o = Command::new("git").args(["clone", "-q"]).arg(&w).arg(&clone).output().unwrap();
        assert!(o.status.success());
        Fixture { root, clone, c: vec![c1, c2, c3, c4], r1 }
    })
}

impl Fixture {
    /// The sources file, `extra` appended to its `source` list. Each test
    /// names its own: the tests run in parallel, and a file another test is
    /// rewriting can be read empty, which collects nothing.
    fn sources(&self, extra: &str, name: &str) -> PathBuf {
        let p = self.root.join(name);
        let url = self.root.join("work");
        std::fs::write(
            &p,
            format!(
                r#"
site:
  title: Test Observatory

project:
  - id: lox
    title: Lox
    repo: r
    catalog: catalog.yaml

matrix:
  - id: wire
    description: Wire features × runtimes.
    project: lox
  - id: lang
    project: lox

repo:
  - name: r
    url: '{0}'
    default_branch: main
    tag: '{TAG}'
  - name: r2
    url: '{0}'
    default_branch: main
    tag: '{TAG}'

component:
  - id: core
    type: library
    project: lox
    match: {{bench: [a/*/16, a/b, solo], claims: [clox], wire: [rust], gone: ['**']}}

source:
  - id: bench
    kind: bench
    title: Bench
    repo: r
    branch: reports
    path: rust.bench.json
    ledger: ledger.yaml
  - id: wire
    kind: conformance
    matrix: wire
    title: Wire
    repo: r
    branch: main
    path: wire.json
    features: features.json
    locate: {{path: 'tests/{{key}}.lox'}}
  - id: claims
    kind: conformance
    matrix: lang
    title: Claims
    repo: r
    branch: reports
    path: claims.json
    ledger: claims-ledger.yaml
    evidence: {{fuzz: fuzz, bench: bench}}
  # after the conformance source that reads it
  - id: fuzz
    kind: fuzz
    title: Fuzz
    repo: r
    branch: reports
    path: rust.fuzz.json
  - id: gone
    kind: bench
    title: Gone
    repo: r
    branch: reports
    path: nope.json
{extra}
"#,
                url.display()
            ),
        )
        .unwrap();
        p
    }

    fn opts(&self, out: &str, extra: &str, name: &str) -> Options {
        Options {
            sources: self.sources(extra, name),
            out: self.root.join(out),
            cache: self.root.join("unused-cache"),
            locals: HashMap::from([("r".to_string(), self.clone.clone()), ("r2".to_string(), self.clone.clone())]),
            strict: false,
            network: true,
        }
    }

    /// The binary, as a consumer runs it.
    fn cli(&self, args: &[&str]) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_langsframew"))
            .arg("collect")
            .args(args)
            .args(["--local", &format!("r2={}", self.clone.display())]) // the second repo, never cloned
            .env("SOURCE_DATE_EPOCH", "1700000000")
            .output()
            .unwrap()
    }

    fn local(&self) -> String {
        format!("r={}", self.clone.display())
    }
}

fn read(p: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

/// `(manifest entry, index)` of a source; no index when unpublished.
fn load(out: &Path, sid: &str) -> (Value, Option<Value>) {
    let m = read(&out.join("manifest.json"));
    let e = m["sources"].as_array().unwrap().iter().find(|s| s["id"] == sid).unwrap().clone();
    if e["status"] != "ok" {
        return (e, None);
    }
    let idx = read(&out.join(e["index"].as_str().unwrap()));
    (e, Some(idx))
}

fn chunk(out: &Path, rel: &Value) -> Value {
    read(&out.join(rel.as_str().unwrap()))
}

fn strs(v: &Value, k: &str) -> Vec<Value> {
    v.as_array().unwrap().iter().map(|x| x[k].clone()).collect()
}

/// The main run, collected once.
fn out() -> &'static Path {
    static O: OnceLock<PathBuf> = OnceLock::new();
    O.get_or_init(|| {
        let f = fixture();
        let o = f.opts("out", "", "a.yaml");
        assert_eq!(collect::run(&o, None), 0);
        o.out
    })
}

/// The run with the size, compile, coverage and ci sources, without the network.
fn out_new() -> &'static Path {
    static O: OnceLock<PathBuf> = OnceLock::new();
    O.get_or_init(|| {
        let f = fixture();
        let mut o = f.opts("out-new", NEW_SOURCES, "n.yaml");
        o.network = false;
        assert_eq!(collect::run(&o, None), 0);
        o.out
    })
}

#[test]
fn bench_versions_cycles_labels() {
    let (f, out) = (fixture(), out());
    let idx = load(out, "bench").1.unwrap();
    let vs = &idx["versions"];
    assert_eq!(
        strs(vs, "label"),
        json!(["0.1.0-dev.1", "0.1.0-dev.2", "unreleased-dev.1", "unreleased-dev.2", "unreleased-dev.3"])
            .as_array()
            .unwrap()
            .clone()
    );
    assert_eq!(
        strs(vs, "cycle"),
        json!(["0.1.0", "0.1.0", "unreleased", "unreleased", "unreleased"]).as_array().unwrap().clone()
    );
    assert_eq!(strs(vs, "commit")[..3], f.c[..3].iter().map(|c| json!(c)).collect::<Vec<_>>()[..]);
    assert_eq!(vs[3]["commit"], "0".repeat(40)); // missing commit is kept as reported
    assert_eq!(vs[0]["id"], f.r1.as_str());
    assert_eq!(vs[0]["date"], "2026-01-02T08:00:00Z");
    assert_eq!(vs[0]["toolchain"], "rustc 1.0");
    assert_eq!(vs[0]["run"], Value::Null);
}

#[test]
fn release_only_on_last_of_released_cycle() {
    let out = out();
    let idx = load(out, "bench").1.unwrap();
    assert_eq!(strs(&idx["versions"], "release"), json!([null, "0.1.0", null, null, null]).as_array().unwrap().clone());
    let rel = chunk(out, &idx["releases"]);
    assert_eq!(rel["versions"], json!([1]));
    assert_eq!(rel["values"].as_array().unwrap().len(), idx["metrics"].as_array().unwrap().len());
}

#[test]
fn cycles_list() {
    let idx = load(out(), "bench").1.unwrap();
    assert_eq!(strs(&idx["cycles"], "id"), json!(["0.1.0", "unreleased"]).as_array().unwrap().clone());
    assert_eq!(idx["cycles"][0]["tag"], "v0.1.0");
    assert_eq!(idx["cycles"][0]["date"], "2026-01-02T10:00:00Z"); // the tag commit's date
    assert_eq!(idx["cycles"][1]["tag"], Value::Null);
    assert_eq!(idx["cycles"][1]["date"], Value::Null);
}

#[test]
fn chunks_align_with_nulls() {
    let out = out();
    let idx = load(out, "bench").1.unwrap();
    let keys: Vec<(Value, Value)> =
        idx["metrics"].as_array().unwrap().iter().map(|m| (m["key"].clone(), m["metric"].clone())).collect();
    assert_eq!(keys, ["a/b/16", "a/b/256", "solo"].map(|k| (json!(k), json!("instructions"))).to_vec());
    let c0 = chunk(out, &idx["cycles"][0]["chunk"]);
    assert_eq!(c0["versions"], json!([0, 1]));
    assert_eq!(c0["values"], json!([[10, 11], [20, 21], [5, null]]));
    let c1 = chunk(out, &idx["cycles"][1]["chunk"]);
    assert_eq!(c1["versions"], json!([2, 3, 4]));
    assert_eq!(c1["values"], json!([[12, 13, 14], [22, 23, 24], [6, null, 7]]));
}

#[test]
fn group_and_param() {
    let idx = load(out(), "bench").1.unwrap();
    let m: HashMap<String, Value> = idx["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x["key"].as_str().unwrap().to_string(), x.clone()))
        .collect();
    assert_eq!((&m["a/b/16"]["group"], &m["a/b/16"]["param"]), (&json!("a/b"), &json!(16)));
    assert_eq!((&m["solo"]["group"], &m["solo"]["param"]), (&Value::Null, &Value::Null));
    assert_eq!(m["solo"]["unit"], "instructions");
    assert_eq!(m["solo"]["type"], "number");
}

#[test]
fn ledger() {
    let out = out();
    let idx = load(out, "bench").1.unwrap();
    assert_eq!(
        idx["ledger"],
        json!([
            {"kind": "accepted", "pr": 5, "bench": "a/b/16", "metric": "instructions", "max_percent": 2.5,
             "renamed_to": null, "reason": "be right (#4)", "version": 2},
            {"kind": "removed", "pr": 99, "bench": "solo", "metric": null, "max_percent": null,
             "renamed_to": "solo2", "reason": "renamed", "version": null}])
    );
    assert_eq!(load(out, "fuzz").1.unwrap()["ledger"], Value::Null);
}

#[test]
fn steps() {
    let out = out();
    let steps = chunk(out, &load(out, "bench").1.unwrap()["steps"])["steps"].clone();
    let step = |version: usize, bench: &str, from: i64, to: i64, limit: f64, status: &str, entry: Value| {
        let percent = (to - from) as f64 / from as f64 * 100.0;
        json!({"version": version, "bench": bench, "metric": "instructions", "from": from, "to": to,
               "percent": percent, "limit": limit, "status": status, "entry": entry})
    };

    // 1 by c1's ledger: none. 2 by c2's 5%: a/b/16 +9.1%, accepted for #5; a/b/256 +4.8% isn't one,
    // though it would be by c3's 4%. 3 by c3's 4%: both. 4 by version 3's, which measured no commit
    // of the repo: none.
    assert_eq!(
        steps,
        json!([
            step(2, "a/b/16", 11, 12, 5.0, "accepted", json!(0)),
            step(3, "a/b/16", 12, 13, 4.0, "unexplained", Value::Null),
            step(3, "a/b/256", 22, 23, 4.0, "unexplained", Value::Null),
        ])
    );
    for sid in ["claims", "fuzz"] {
        assert_eq!(load(out, sid).1.unwrap()["steps"], Value::Null);
    }
}

#[test]
fn ledger_limits_warn() {
    let f = fixture();
    let p = f.sources("", "l.yaml");
    let o = f.cli(&[
        "--sources",
        p.to_str().unwrap(),
        "--out",
        f.root.join("o-l").to_str().unwrap(),
        "--local",
        &f.local(),
    ]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("bench: the ledger limits instruction, which no report has"), "{err}");
    let c4 = &f.c[3][..10];
    assert!(err.contains(&format!("bench: ledger ledger.yaml at {c4}: `limits` maps metric names")), "{err}");
}

#[test]
fn evidence_names_sources_of_its_kind() {
    let f = fixture();
    let conf = "  - {id: c2, kind: conformance, matrix: wire, title: C, repo: r, branch: main, path: wire.json";
    for (i, extra) in [
        format!("{conf}, evidence: {{fuzz: bench}}}}\n"),
        format!("{conf}, evidence: {{bench: nope}}}}\n"),
        format!("{conf}, evidence: {{tests: fuzz}}}}\n"),
        "  - {id: b2, kind: bench, title: B, repo: r, branch: reports, path: b.json, evidence: {fuzz: fuzz}}\n"
            .to_string(),
    ]
    .iter()
    .enumerate()
    {
        let p = f.sources(extra, &format!("bad-evidence-{i}.yaml"));
        let o = f.cli(&["--sources", p.to_str().unwrap(), "--out", f.root.join("o-bad-ev").to_str().unwrap()]);
        assert_eq!(o.status.code(), Some(2), "{extra}");
    }
}

#[test]
fn locate_is_a_path_and_a_declared_repo() {
    let f = fixture();
    let src = "  - {id: b2, kind: bench, title: B, repo: r, branch: reports, path: b.json";
    for (i, extra) in [
        format!("{src}, locate: {{repo: nope, path: '{{key}}'}}}}\n"),
        format!("{src}, locate: {{line: 1, path: '{{key}}'}}}}\n"),
        format!("{src}, locate: '{{key}}'}}\n"),
        "  - {id: c2, kind: ci, title: C, repo: r, locate: {path: x}}\n".to_string(),
    ]
    .iter()
    .enumerate()
    {
        let p = f.sources(extra, &format!("bad-locate-{i}.yaml"));
        let o = f.cli(&["--sources", p.to_str().unwrap(), "--out", f.root.join("o-bad-loc").to_str().unwrap()]);
        assert_eq!(o.status.code(), Some(2), "{extra}");
    }
}

#[test]
fn ledger_only_on_bench_and_conformance() {
    let f = fixture();
    let extra = "  - {id: f2, kind: fuzz, title: F, repo: r, branch: reports, path: f.json, ledger: x.yaml}\n";
    let p = f.sources(extra, "bad-ledger.yaml");
    let o = f.cli(&["--sources", p.to_str().unwrap(), "--out", f.root.join("o-bad").to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn bench_shard() {
    let out = out();
    let idx = load(out, "bench").1.unwrap();
    assert_eq!(
        chunk(out, &idx["versions"][0]["shard"]),
        json!({"benches": {"a/b/16": {"instructions": 10}, "a/b/256": {"instructions": 20}, "solo": {"instructions": 5}},
               "locations": {}})
    );
}

#[test]
fn locations() {
    let (f, out) = (fixture(), out());
    let idx = load(out, "bench").1.unwrap();
    let shard = chunk(out, &idx["versions"][4]["shard"]);
    let tip = git(&f.root.join("work"), &["rev-parse", "main"], None);
    let url = f.root.join("work").display().to_string();
    assert_eq!(
        shard["locations"],
        json!({
            "a/b/16": {"path": "tests/a.lox", "span": [2, 2], "commit": f.c[3], "pinned": true,
                       "url": format!("{url}/blob/{}/tests/a.lox#L2", f.c[3])},
            "a/b/256": {"path": "features.json", "span": null, "commit": tip, "pinned": false,
                        "url": format!("{url}/blob/{tip}/features.json")},
            "other": {"path": "src.txt", "span": null, "commit": f.c[0], "pinned": true,
                      "url": format!("{url}/blob/{}/src.txt", f.c[0])}})
    );
    assert!(shard.get("sources").is_none());
    // `locate`: a test id that is a file there gets it; one that isn't, nothing
    let idx = load(out, "wire").1.unwrap();
    let wire = chunk(out, &idx["versions"][0]["shard"]);
    assert_eq!(wire["locations"].as_object().unwrap().keys().collect::<Vec<_>>(), ["a"]);
    assert_eq!(wire["locations"]["a"]["path"], "tests/a.lox");
}

#[test]
fn locations_warn_for_what_the_report_named() {
    let f = fixture();
    let o = f.cli(&[
        "--sources",
        f.sources("", "w.yaml").to_str().unwrap(),
        "--out",
        f.root.join("o-w").to_str().unwrap(),
        "--local",
        &f.local(),
    ]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("bench: sources.solo: nope.rs isn't in r"), "{err}");
    assert!(err.contains("bench: sources.other: span (1, 9) isn't within src.txt"), "{err}");
    assert!(!err.contains("sources.b"), "{err}"); // `locate` misses are quiet
}

#[test]
fn missing_commit_warns() {
    let f = fixture();
    let p = f.sources("", "w2.yaml");
    let o =
        f.cli(&["--sources", p.to_str().unwrap(), "--out", f.root.join("o2").to_str().unwrap(), "--local", &f.local()]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("not in r"), "{err}");
    assert!(err.contains("unpublished"), "{err}");
}

#[test]
fn unpublished_path_missing() {
    let (entry, idx) = load(out(), "gone");
    assert!(idx.is_none());
    assert_eq!(entry["status"], "unpublished");
    assert!(entry["reason"].as_str().unwrap().contains("path not found"));
    assert!(entry.get("index").is_none());
}

#[test]
fn manifest() {
    let m = read(&out().join("manifest.json"));
    assert_eq!(m["format"], 12);
    assert_eq!(
        strs(&m["sources"], "id"),
        json!(["bench", "wire", "claims", "fuzz", "gone"]).as_array().unwrap().clone()
    );
    let e = &m["sources"][0];
    assert_eq!(
        (&e["kind"], &e["repo"], &e["matrix"], &e["status"]),
        (&json!("bench"), &json!("r"), &Value::Null, &json!("ok"))
    );
    assert!(
        regex::Regex::new(r"^sources/bench/index\.[0-9a-f]{12}\.json$").unwrap().is_match(e["index"].as_str().unwrap())
    );
    assert_eq!(m["site"], json!({"title": "Test Observatory"}));
    // A bench source is compared with nothing until a comparison names it.
    assert_eq!(m["comparisons"], json!([]));
    assert_eq!(m["projects"], json!([{"id": "lox", "title": "Lox", "description": null, "repo": "r"}]));
    assert_eq!(
        m["matrices"],
        json!([{"id": "wire", "description": "Wire features × runtimes.", "project": "lox"},
               {"id": "lang", "description": null, "project": "lox"}])
    );
}

/// What the dataset was built from: the newest report of the repository, whichever source has it,
/// and the run, unless the output is to depend on the input only.
#[test]
fn built_from() {
    let f = fixture();
    let again = "
  - id: again
    kind: coverage
    title: Of the same repository, by its other name
    repo: r2
    branch: reports
    path: x.coverage.json
";
    let p = f.sources(&format!("{NEW_SOURCES}{again}"), "b.yaml");
    let built = |name: &str, epoch: Option<&str>| {
        let out = f.root.join(name);
        let mut c = Command::new(env!("CARGO_BIN_EXE_langsframew"));
        c.args(["collect", "--no-network", "--sources", p.to_str().unwrap(), "--out", out.to_str().unwrap()])
            .args(["--local", &f.local(), "--local", &format!("r2={}", f.clone.display())])
            .env("GITHUB_SERVER_URL", "https://github.com")
            .env("GITHUB_REPOSITORY", "o/observatory")
            .env("GITHUB_RUN_ID", "7")
            .env_remove("SOURCE_DATE_EPOCH");
        if let Some(e) = epoch {
            c.env("SOURCE_DATE_EPOCH", e);
        }
        assert!(c.output().unwrap().status.success());
        (read(&out.join("manifest.json")), out)
    };
    let (m, out) = built("o-run", None);
    assert_eq!(m["run"], "https://github.com/o/observatory/actions/runs/7");

    let versions: Vec<Value> = ["bench", "wire", "claims", "fuzz", "size", "compile", "cov", "again"]
        .iter()
        .filter_map(|id| load(&out, id).1)
        .map(|i| i["versions"].as_array().unwrap().last().unwrap().clone())
        .collect();
    let newest = versions.iter().map(|v| v["date"].as_str().unwrap()).max().unwrap();
    let reports = m["reports"].as_array().unwrap();
    assert_eq!(strs(&m["reports"], "repo"), ["r"]);
    assert_eq!(reports[0]["published"], newest);
    assert!(versions.iter().any(|v| v["date"] == newest && v["commit"] == reports[0]["commit"]), "{reports:?}");

    let (fixed, _) = built("o-fixed", Some("0"));
    assert_eq!((&fixed["run"], &fixed["generated"]), (&Value::Null, &json!("1970-01-01T00:00:00Z")));
    assert_eq!(fixed["reports"], m["reports"]);
}

#[test]
fn components() {
    let f = fixture();
    let out = out();
    let m = read(&out.join("manifest.json"));
    let c = &m["components"][0];
    assert_eq!(
        (&c["id"], &c["title"], &c["type"], &c["description"], &c["project"], &c["sources"]),
        (
            &json!("core"),
            &json!("core"),
            &json!("library"),
            &Value::Null,
            &json!("lox"),
            &json!(["bench", "claims", "wire"])
        )
    );
    assert!(
        regex::Regex::new(r"^sources/component-core\.[0-9a-f]{12}\.json$")
            .unwrap()
            .is_match(c["members"].as_str().unwrap())
    );
    // `*` stays within a segment, and a conformance pattern matches the subject's name, axes aside
    assert_eq!(
        read(&out.join(c["members"].as_str().unwrap())),
        json!({"sources": {
            "bench": ["a/b/16", "solo"],
            "claims": ["clox[target=x86]/classes", "clox[target=x86]/closures", "clox[target=x86]/maps", "clox[target=x86]/strings"],
            "wire": ["rust/envelope", "rust/handshake"],
        }})
    );
    let p = f.sources("", "c.yaml");
    let o = f.cli(&[
        "--sources",
        p.to_str().unwrap(),
        "--out",
        f.root.join("o-c").to_str().unwrap(),
        "--local",
        &f.local(),
    ]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains(r#"component core: bench: "a/b" matches nothing"#), "{err}");
    assert!(!err.contains("component core: gone"), "{err}"); // unpublished: no keys to match
}

#[test]
fn a_comparison() {
    let f = fixture();
    let extra = "
comparison:
  - id: sizes
    title: Sizes
    against: {source: bench, name: Small, keys: a/*/16}
    sources:
      - {source: bench, name: Large, keys: a/*/256}
      - {source: bench, name: Huge, keys: a/*/4096}
      - {source: gone}
";
    let p = f.sources(extra, "cmp.yaml");
    let out = f.root.join("o-cmp");
    let o = f.cli(&["--sources", p.to_str().unwrap(), "--out", out.to_str().unwrap(), "--local", &f.local()]);
    let m = read(&out.join("manifest.json"));
    assert_eq!(strs(&m["comparisons"], "id"), ["sizes"]);
    let summary = read(&out.join(m["summary"].as_str().unwrap()));
    assert_eq!(summary["ratios"], json!({"sizes": [{"ratio": 1.714286, "keys": 1, "better": "lower"}, null, null]}));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains(r#"comparison sizes: Huge: bench has no instructions under "a/*/4096""#), "{err}");
    assert!(!err.contains("comparison sizes: Gone"), "{err}"); // the manifest says it's unpublished
}

#[test]
fn summary() {
    let out = out();
    let m = read(&out.join("manifest.json"));
    assert!(
        regex::Regex::new(r"^sources/summary\.[0-9a-f]{12}\.json$").unwrap().is_match(m["summary"].as_str().unwrap())
    );
    let cards = read(&out.join(m["summary"].as_str().unwrap()))["sources"].clone();
    let mut ids: Vec<&String> = cards.as_object().unwrap().keys().collect();
    ids.sort();
    assert_eq!(ids, ["bench", "claims", "fuzz", "wire"]); // ok sources only
    let idx = load(out, "bench").1.unwrap();
    let last = idx["versions"].as_array().unwrap().last().unwrap();
    let c = &cards["bench"];
    assert_eq!((&c["label"], &c["date"], &c["release"]), (&last["label"], &last["date"], &last["release"]));
    assert_eq!(c["spark"].as_array().unwrap().last().unwrap(), &json!(1.0)); // relative to the newest version
    assert_eq!(c["badge"], Value::Null);
    assert_eq!(cards["fuzz"]["sparkLabel"], "total executions");
    assert!(["s-pass", "s-fail"].contains(&cards["fuzz"]["badge"]["cls"].as_str().unwrap()));
    assert!(regex::Regex::new(r"\d+ \w+").unwrap().is_match(cards["wire"]["badge"]["text"].as_str().unwrap()));
    assert_eq!(cards["claims"]["badge"], json!({"text": "3 proven, 1 unsupported", "cls": "s-partial"}));
}

fn snap(d: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![d.to_path_buf()];
    while let Some(p) = stack.pop() {
        for e in std::fs::read_dir(&p).unwrap() {
            let e = e.unwrap().path();
            if e.is_dir() {
                stack.push(e);
            } else {
                out.push((e.strip_prefix(d).unwrap().to_path_buf(), std::fs::read(&e).unwrap()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn hashed_names_stable_and_stale_removed() {
    let f = fixture();
    let p = f.sources("", "h.yaml");
    let (a, b) = (f.root.join("ra"), f.root.join("rb"));
    let run = |o: &Path| {
        f.cli(&["--sources", p.to_str().unwrap(), "--out", o.to_str().unwrap(), "--local", &f.local()]).status.code()
    };
    assert_eq!(run(&a), Some(0));
    assert_eq!(run(&b), Some(0));
    assert_eq!(snap(&a), snap(&b));
    let stale = a.join("sources/bench/index.000000000000.json");
    std::fs::write(&stale, "{}").unwrap();
    assert_eq!(run(&a), Some(0));
    assert!(!stale.exists());
    assert_eq!(snap(&a), snap(&b));
}

#[test]
fn strict() {
    let f = fixture();
    let p = f.sources("", "st.yaml");
    let o = f.cli(&[
        "--sources",
        p.to_str().unwrap(),
        "--out",
        f.root.join("rs").to_str().unwrap(),
        "--local",
        &f.local(),
        "--strict",
    ]);
    assert_eq!(o.status.code(), Some(1));
}

#[test]
fn fuzz_normalisation() {
    let out = out();
    let idx = load(out, "fuzz").1.unwrap();
    let ms = idx["metrics"].as_array().unwrap();
    let order: Vec<(String, String)> =
        ms.iter().map(|m| (m["key"].as_str().unwrap().into(), m["metric"].as_str().unwrap().into())).collect();
    let mut set = order.clone();
    set.sort();
    let mut want: Vec<(String, String)> = ["t1", "t2"]
        .iter()
        .flat_map(|t| ["executions", "corpus", "findings", "seconds"].map(|m| (t.to_string(), m.to_string())))
        .chain(
            [("proptest/p_ok", "verdict"), ("proptest/p_bad", "verdict"), ("proptest", "cases")]
                .map(|(a, b)| (a.into(), b.into())),
        )
        .collect();
    want.sort();
    assert_eq!(set, want);
    let at = |k: &str, m: &str| order.iter().position(|x| x.0 == k && x.1 == m).unwrap();
    assert_eq!(ms[at("proptest/p_ok", "verdict")]["type"], "verdict");
    assert_eq!(ms[at("proptest/p_ok", "verdict")]["group"], "proptest");
    assert_eq!(ms[at("proptest", "cases")]["group"], Value::Null);
    let vals = &chunk(out, &idx["cycles"][0]["chunk"])["values"];
    assert_eq!(vals[at("t1", "executions")], json!([100]));
    assert_eq!(vals[at("t2", "executions")], json!([null])); // error: a gap, never a zero
    assert_eq!(vals[at("t2", "seconds")], json!([null]));
    assert_eq!(vals[at("proptest/p_ok", "verdict")], json!(["pass"]));
    assert_eq!(vals[at("proptest/p_bad", "verdict")], json!(["fail"]));
    assert_eq!(vals[at("proptest", "cases")], json!([1000]));
    let v = &idx["versions"][0];
    assert_eq!(v["run"], "http://run/1");
    let shard = chunk(out, &v["shard"]);
    assert!(shard.get("commit").is_none());
    assert!(shard.get("run").is_none());
    assert_eq!(shard["targets"]["t2"], json!({"error": "build failed"}));
}

#[test]
fn conformance_runtime_shape() {
    let out = out();
    let idx = load(out, "wire").1.unwrap();
    assert_eq!(strs(&idx["versions"], "label"), json!(["0.1.0-dev.1", "unreleased-dev.1"]).as_array().unwrap().clone());
    assert_eq!(idx["matrix"], "wire");
    assert_eq!(
        idx["features"],
        json!({"envelope": {"title": "Envelope", "description": "d1", "requires": null, "levels": null, "checks": null, "tests": null,
                            "since": null, "replaces": null, "parent": null, "optional": false, "retired": false},
               "handshake": {"title": "Handshake", "description": "d2", "requires": null, "levels": null, "checks": null, "tests": null,
                             "since": null, "replaces": null, "parent": null, "optional": false, "retired": false}})
    );
    let keys: Vec<(Value, Value)> =
        idx["metrics"].as_array().unwrap().iter().map(|m| (m["key"].clone(), m["metric"].clone())).collect();
    assert_eq!(
        keys,
        [
            ("rust/envelope", "state"),
            ("rust/envelope", "verdict"),
            ("rust/handshake", "state"),
            ("rust/handshake", "verdict")
        ]
        .map(|(a, b)| (json!(a), json!(b)))
        .to_vec()
    );
    assert_eq!(idx["metrics"][0]["type"], "state");
    assert_eq!(idx["metrics"][0]["group"], "rust");
    assert_eq!(chunk(out, &idx["cycles"][0]["chunk"])["values"], json!([["supported"], ["proven"], [null], [null]]));
    // Without `requires`, the state decides; a proven feature that's now partial regressed.
    assert_eq!(
        chunk(out, &idx["cycles"][1]["chunk"])["values"],
        json!([["partial"], ["regressed"], ["ignored"], ["ignored"]])
    );
    let mut shard = chunk(out, &idx["versions"][0]["shard"]);
    shard.as_object_mut().unwrap().remove("locations"); // see `locations`
    assert_eq!(
        shard,
        json!({"subjects": {"rust": {"envelope": {"state": "supported", "level": null, "reported_level": null,
                                                  "lowered": null, "proven_by": ["a", "b"], "fuzzed_by": null,
                                                  "benched_by": null, "note": null, "tracking": null, "failing": null,
                                                  "flags": null, "absent": null}}},
               "against": {}, "roles": {}, "evidence": {"fuzz": null}})
    );
    assert_eq!(
        chunk(out, &idx["versions"][1]["shard"])["subjects"]["rust"]["handshake"],
        json!({"state": "ignored", "level": null, "reported_level": null, "lowered": null, "proven_by": null,
               "fuzzed_by": null, "benched_by": null, "note": null, "tracking": null, "failing": ["y", "z"],
               "flags": null, "absent": null})
    );
    assert_eq!(idx["evidence"], json!({"fuzz": null, "bench": null}));
}

/// Claims published a column at a time: one version per commit, its last, which says what
/// each column kept from an earlier one measured.
#[test]
fn claims_columns_published_apart() {
    let f = fixture();
    let extra = "  - {id: columns, kind: conformance, matrix: lang, title: Columns, repo: r, branch: reports, path: columns.json}";
    let opts = f.opts("out-columns", extra, "columns.yaml");
    assert_eq!(collect::run(&opts, None), 0);
    let out = &opts.out;
    let idx = load(out, "columns").1.unwrap();
    assert_eq!(strs(&idx["versions"], "commit"), [json!(f.c[0]), json!(f.c[2])]);
    assert_eq!(strs(&idx["versions"], "label"), ["0.1.0-dev.1", "unreleased-dev.1"]);
    assert_eq!(strs(&idx["versions"], "measured"), [json!({}), json!({"clox[target=mac]": f.c[0]})]);
    let shard = chunk(out, &idx["versions"][1]["shard"]);
    let columns: Vec<&String> = shard["subjects"].as_object().unwrap().keys().collect();
    assert_eq!(columns, ["clox[target=arm]", "clox[target=mac]", "clox[target=x86]"]);
}

#[test]
fn claims_verdicts() {
    let (f, out) = (fixture(), out());
    let idx = load(out, "claims").1.unwrap();
    assert_eq!(
        idx["features"]["closures"],
        json!({"title": "Closures", "description": null, "requires": "passes", "levels": ["builds", "passes", "fuzzed"],
               "checks": {"fuzzed": {"by": "fuzz", "within": null}}, "tests": null, "since": null, "replaces": null, "parent": null, "optional": false,
               "retired": false})
    );
    assert_eq!(idx["features"]["strings"]["requires"], Value::Null);
    assert_eq!(strs(&idx["versions"], "commit"), [&f.c[0], &f.c[2], &f.c[3]].map(|c| json!(c)).to_vec());
    let mut vals: HashMap<(String, String), Vec<Value>> = HashMap::new();
    for cyc in idx["cycles"].as_array().unwrap() {
        let ch = chunk(out, &cyc["chunk"]);
        for (i, m) in idx["metrics"].as_array().unwrap().iter().enumerate() {
            let k = (m["key"].as_str().unwrap().to_string(), m["metric"].as_str().unwrap().to_string());
            vals.entry(k).or_default().extend(ch["values"][i].as_array().unwrap().iter().cloned());
        }
    }
    let v = |feat: &str, m: &str| Value::Array(vals[&(format!("clox[target=x86]/{feat}"), m.to_string())].clone());
    assert_eq!(v("closures", "level"), json!(["passes", "builds", null]));
    // Acknowledged at PR #5 (c3, the second version): the drop there isn't a regression.
    assert_eq!(v("closures", "verdict"), json!(["proven", "unproven", "unsupported"]));
    assert_eq!(
        idx["ledger"],
        json!([
            {"kind": "acknowledged", "subject": "clox[target=x86]", "feature": "closures", "pr": 5, "commit": null,
             "reason": "claimed too early", "version": 1},
            {"kind": "acknowledged", "subject": "clox[target=x86]", "feature": "strings", "pr": null, "commit": "f".repeat(40),
             "reason": null, "version": null}])
    );
    assert_eq!(idx["evidence"], json!({"fuzz": "fuzz", "bench": "bench"}));
    // `fuzzed` is checked against the fuzz source's one version (t1 ran clean, t2 errored, p_bad fails).
    assert_eq!(v("classes", "level"), json!(["builds", "fuzzed", "passes"]));
    assert_eq!(v("classes", "verdict"), json!(["unproven", "proven", "proven"]));
    let shard = |i: usize| chunk(out, &idx["versions"][i]["shard"]);
    let fuzz = load(out, "fuzz").1.unwrap();
    assert_eq!(shard(1)["evidence"], json!({"fuzz": fuzz["versions"][0]["id"]}));
    let classes = &shard(1)["subjects"]["clox[target=x86]"]["classes"];
    assert_eq!((&classes["fuzzed_by"], &classes["benched_by"]), (&json!(["proptest/p_ok", "t1"]), &json!(["a/b/16"])));
    assert_eq!(
        shard(2)["subjects"]["clox[target=x86]"]["classes"]["lowered"],
        json!({"from": "fuzzed", "level": "fuzzed", "why": [
            {"key": "nope", "reason": "missing"}, {"key": "proptest/p_bad", "reason": "failing"},
            {"key": "t2", "reason": "missing"}]})
    );
    // `maps` requires `fuzzed`: unproven until a clean target is named.
    assert_eq!(v("maps", "level"), json!([null, "passes", "fuzzed"]));
    assert_eq!(v("maps", "verdict"), json!([null, "unproven", "proven"]));
    assert_eq!(
        shard(1)["subjects"]["clox[target=x86]"]["maps"]["lowered"]["why"],
        json!([{"key": null, "reason": "none named"}])
    );
    // A level off the ladder counts as none; no `requires` lets the state decide.
    assert_eq!(v("strings", "level"), json!([null, null, null]));
    assert_eq!(v("strings", "verdict"), json!(["partial", "proven", "proven"]));
}

#[test]
fn size() {
    let out = out_new();
    let idx = load(out, "size").1.unwrap();
    let ms: Vec<Value> = idx["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| json!([m["key"], m["metric"], m["unit"], m["better"]]))
        .collect();
    assert_eq!(ms, vec![json!(["cli/x", "bytes", "bytes", "lower"]), json!(["cli/x", "gzip_bytes", "bytes", "lower"])]);
    assert_eq!(idx["versions"][0]["cycle"], "0.1.0");
    assert_eq!(idx["versions"][0]["run"], "http://run/s1");
    assert_eq!(idx["metrics"][0]["target"], Value::Null);
    assert_eq!(chunk(out, &idx["releases"])["values"], json!([[1000], [400]]));
    assert_eq!(
        chunk(out, &idx["versions"][1]["shard"]),
        json!({"artifacts": {"cli/x": {"bytes": 900, "gzip_bytes": null}}, "locations": {}})
    );
}

#[test]
fn compile() {
    let out = out_new();
    let idx = load(out, "compile").1.unwrap();
    let ms: Vec<Value> =
        idx["metrics"].as_array().unwrap().iter().map(|m| json!([m["key"], m["metric"], m["unit"]])).collect();
    assert_eq!(ms, ["a", "b", "total"].map(|k| json!([k, "seconds@github-hosted", "s"])).to_vec());
    let shard = chunk(out, &idx["versions"][0]["shard"]);
    assert_eq!(shard["total_seconds"], 12.5);
    assert_eq!(shard["profile"], "release");
    assert!(shard.get("commit").is_none());
}

#[test]
fn coverage() {
    let out = out_new();
    let idx = load(out, "cov").1.unwrap();
    let ms = idx["metrics"].as_array().unwrap();
    let at = |k: &str, m: &str| ms.iter().position(|x| x["key"] == k && x["metric"] == m).unwrap();
    assert_eq!(ms[at("total", "lines")]["better"], "higher");
    assert_eq!(ms[at("total", "lines")]["unit"], "%");
    let vals = &chunk(out, &idx["releases"])["values"];
    assert_eq!(vals[at("total", "lines")], json!([80.0]));
    assert_eq!(vals[at("total", "functions")], json!([33.33]));
    assert_eq!(vals[at("a", "lines")], json!([null]));
}

#[test]
fn better_elsewhere() {
    let out = out_new();
    let idx = load(out, "fuzz").1.unwrap();
    let b = |k: &str, m: &str| {
        idx["metrics"].as_array().unwrap().iter().find(|x| x["key"] == k && x["metric"] == m).unwrap()["better"].clone()
    };
    assert_eq!(b("t1", "executions"), "higher");
    assert_eq!(b("t1", "corpus"), "higher");
    assert_eq!(b("t1", "findings"), "lower");
    assert_eq!(b("t1", "seconds"), Value::Null);
    assert_eq!(b("proptest", "cases"), Value::Null);
    assert_eq!(b("proptest/p_ok", "verdict"), Value::Null);
    let wire = load(out, "wire").1.unwrap();
    assert!(wire["metrics"].as_array().unwrap().iter().all(|m| m["better"].is_null()));
}

/// A workflow run as the API gives it: a passing push run of `build`, with `with` over it.
fn api_run(id: i64, sha: &str, with: Value) -> Value {
    let (start, end) = ("2026-01-03T10:00:00Z", "2026-01-03T10:05:30Z");
    let mut r = json!({"id": id, "name": "build", "head_sha": sha, "event": "push", "conclusion": "success",
                       "run_attempt": 1, "run_started_at": start, "created_at": start,
                       "updated_at": end, "html_url": format!("https://github.com/o/r/actions/runs/{id}")});
    for (k, v) in with.as_object().unwrap() {
        r[k] = v.clone();
    }
    r
}

fn run_ci(out: &str, network: bool, runs: impl Fn() -> Result<Vec<Value>, SourceError> + 'static) -> PathBuf {
    let f = fixture();
    let mut o = f.opts(out, NEW_SOURCES, &format!("{out}.yaml"));
    o.network = network;
    let code = collect::run(&o, Some(Box::new(move |_url: &str, _branch: &str, _token: Option<&str>| runs())));
    assert_eq!(code, 0);
    o.out
}

#[test]
fn ci() {
    let c = fixture().c.clone();
    let late = json!({"conclusion": "failure", "run_attempt": 2, "run_started_at": "2026-01-04T10:00:00Z",
                       "created_at": "2026-01-04T10:00:00Z", "updated_at": "2026-01-04T10:00:07Z"});
    let runs = vec![
        api_run(3, &c[2], late),
        api_run(2, &c[1], json!({"name": "lint", "event": "schedule", "conclusion": "cancelled"})),
        api_run(1, &"f".repeat(40), json!({})),
    ];
    let out = run_ci("ci1", true, move || Ok(runs.clone()));
    let (entry, idx) = load(&out, "ci");
    let idx = idx.unwrap();
    assert_eq!(entry["status"], "ok");
    assert_eq!(idx["path"], Value::Null);
    assert_eq!(idx["branch"], "main");
    assert_eq!(strs(&idx["versions"], "id"), json!(["run-1", "run-2", "run-3"]).as_array().unwrap().clone());
    assert_eq!(
        strs(&idx["versions"], "cycle"),
        json!(["unreleased", "0.1.0", "unreleased"]).as_array().unwrap().clone()
    );
    assert_eq!(idx["versions"][1]["commit"], c[1].as_str());
    assert_eq!(idx["versions"][2]["run"], "https://github.com/o/r/actions/runs/3");
    let order: Vec<(String, String)> = idx["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["key"].as_str().unwrap().into(), m["metric"].as_str().unwrap().into()))
        .collect();
    let want: Vec<(String, String)> = ["build", "lint"]
        .iter()
        .flat_map(|k| ["attempts", "conclusion", "duration_s"].map(|m| (k.to_string(), m.to_string())))
        .collect();
    assert_eq!(order, want);
    let at = |k: &str, m: &str| order.iter().position(|x| x.0 == k && x.1 == m).unwrap();
    let cyc = |id: &str| idx["cycles"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap()["chunk"].clone();
    let ch = chunk(&out, &cyc("unreleased"));
    assert_eq!(ch["versions"], json!([0, 2]));
    assert_eq!(ch["values"][at("build", "duration_s")], json!([330, 7]));
    assert_eq!(ch["values"][at("build", "conclusion")], json!(["pass", "fail"]));
    assert_eq!(ch["values"][at("build", "attempts")], json!([1, 2]));
    assert_eq!(ch["values"][at("lint", "duration_s")], json!([null, null]));
    assert_eq!(chunk(&out, &cyc("0.1.0"))["values"][at("lint", "conclusion")], json!([null]));
    assert_eq!(idx["metrics"][1]["better"], Value::Null);
    assert_eq!(idx["metrics"][2]["better"], "lower");
    let shard = chunk(&out, &idx["versions"][2]["shard"]);
    assert_eq!(shard["conclusion"], "failure");
    assert_eq!(shard["workflow"], "build");
}

#[test]
fn ci_failure_is_unpublished() {
    let out =
        run_ci("ci2", true, || Err(SourceError("GitHub API 403 for o/r (rate limited; set GITHUB_TOKEN)".into())));
    let (entry, _) = load(&out, "ci");
    assert_eq!(entry["status"], "unpublished");
    assert!(entry["reason"].as_str().unwrap().contains("rate limited"));
}

#[test]
fn no_network() {
    let out = run_ci("ci3", false, || panic!("the API was called without the network"));
    let (entry, _) = load(&out, "ci");
    assert_eq!(entry["status"], "unpublished");
    assert!(entry["reason"].as_str().unwrap().contains("--no-network"));
    assert_eq!(load(&out, "bench").0["status"], "ok");
}

#[test]
fn clone_into_cache_and_reuse() {
    let f = fixture();
    let cache = f.root.join("cache");
    let p = f.sources("", "co.yaml");
    let co = f.root.join("co");
    let args = ["--sources", p.to_str().unwrap(), "--out", co.to_str().unwrap(), "--cache", cache.to_str().unwrap()];
    assert_eq!(f.cli(&args).status.code(), Some(0));
    let idx = load(&f.root.join("co"), "bench").1.unwrap();
    assert_eq!(strs(&idx["versions"], "label")[..2], [json!("0.1.0-dev.1"), json!("0.1.0-dev.2")]);
    assert!(cache.join("r").exists());
    assert_eq!(f.cli(&args).status.code(), Some(0)); // reuse
}

#[test]
fn local_checkout_is_not_written() {
    let f = fixture();
    let refs = || {
        String::from_utf8(Command::new("git").arg("-C").arg(&f.clone).arg("for-each-ref").output().unwrap().stdout)
            .unwrap()
    };
    let (before, head) = (refs(), std::fs::read(f.clone.join(".git/HEAD")).unwrap());
    let p = f.sources("", "ro.yaml");
    let o =
        f.cli(&["--sources", p.to_str().unwrap(), "--out", f.root.join("ro").to_str().unwrap(), "--local", &f.local()]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(before, refs());
    assert_eq!(head, std::fs::read(f.clone.join(".git/HEAD")).unwrap());
}

fn config(doc: &str) -> Result<collect::config::Config, collect::ConfigError> {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("s.yaml");
    std::fs::write(&p, doc).unwrap();
    collect::config::load_config(&p)
}

#[test]
fn bad_config_exits_2() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("s.yaml");
    std::fs::write(
        &p,
        "[[source]]\nid = \"Bad Id\"\nkind = \"bench\"\ntitle = \"t\"\nrepo = \"x\"\nbranch = \"b\"\npath = \"p\"\n",
    )
    .unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_langsframew"))
        .args(["collect", "--sources", p.to_str().unwrap(), "--out", d.path().join("o").to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn yaml_rules() {
    use collect::config::parse_config;
    assert_eq!(parse_config("s.yaml", ""), Ok(json!({})));
    assert_eq!(
        parse_config("s.yml", "a: &x {b: 1}\nc:\n  <<: *x\n  d: no\n"),
        Ok(json!({"a": {"b": 1}, "c": {"b": 1, "d": "no"}}))
    );
    for doc in ["a: 1\na: 2\n", "a: !t 1\n", "a: .nan\n", "1: a\n", "- a\n", "a: [\n"] {
        assert!(parse_config("s.yaml", doc).is_err(), "{doc}");
    }
    assert_eq!(parse_config("s.json", r#"{"a": [1, "b"]}"#), Ok(json!({"a": [1, "b"]})));
    assert!(parse_config("s.toml", "a = 1\n").unwrap_err().contains("TOML"));
}

#[test]
fn site_defaults() {
    let c = config("").unwrap();
    assert_eq!(c.site, json!({"title": "Observatory"}));
    assert!(c.comparisons.is_empty());
    assert_eq!((c.projects, c.matrices), (json!([]), json!([])));
}

/// `v` with `k` set to `x` (or removed, for null).
fn with(v: &Value, k: &str, x: Value) -> Value {
    let mut v = v.clone();
    if x.is_null() {
        v.as_object_mut().unwrap().remove(k);
    } else {
        v[k] = x;
    }
    v
}

#[test]
fn bad_site_project_and_matrix() {
    let repo = json!({"name": "r", "url": "u", "default_branch": "main", "tag": TAG});
    let lox = json!({"id": "lox", "repo": "r"});
    let matrix = json!({"id": "wire", "project": "lox"});
    let wire = json!({"id": "w", "kind": "conformance", "matrix": "wire", "title": "t", "repo": "r", "branch": "b",
                      "path": "p"});
    let all = json!({"repo": [repo], "project": [lox], "matrix": [matrix], "source": [wire]});
    assert!(
        config(
            &json!({"repo": [repo], "project": [lox], "matrix": [matrix],
                           "source": [with(&wire, "features", json!("f.yaml"))]})
            .to_string()
        )
        .is_ok()
    );
    for doc in [
        json!({"repo": [repo], "project": [lox], "source": [wire]}), // undeclared matrix
        json!({"repo": [repo], "project": [lox], "matrix": [with(&matrix, "id", json!("Wire"))]}), // bad id
        json!({"repo": [repo], "project": [lox], "matrix": [matrix, matrix]}), // duplicate
        json!({"matrix": [with(&matrix, "project", Value::Null)]}),  // no project
        json!({"repo": [repo], "project": [lox], "matrix": [with(&matrix, "project", json!("rox"))]}), // undeclared project
        json!({"repo": [repo], "project": [with(&lox, "id", json!("Lox"))]}),                          // bad project id
        json!({"repo": [repo], "project": [lox, lox]}), // duplicate project
        json!({"project": [lox]}),                      // undeclared repo
        json!({"repo": [repo], "project": [with(&lox, "catalog", json!({"repo": "r", "path": "c.yaml"}))]}), // a catalog is a path
        json!({"repo": [repo], "project": [lox], "matrix": [matrix],
               "source": [with(&wire, "features", json!({"repo": "r", "path": "f.yaml"}))]}),
        json!({"repo": [repo], "project": {"title": "T"}}), // moved to `site`
        json!({"site": {"title": ""}}),
        with(&all, "site", json!({"baseline": {"source": "w"}})), // now `comparison`
    ] {
        assert!(config(&doc.to_string()).is_err(), "{doc}");
    }
}

#[test]
fn comparisons() {
    let src = |id: &str, kind: &str| json!({"id": id, "kind": kind, "title": id.to_uppercase(), "repo": "r", "branch": "b", "path": "p"});
    let doc = json!({"repo": [{"name": "r", "url": "u", "default_branch": "main", "tag": TAG}],
                     "source": [src("rust", "bench"), src("ts", "bench"), src("go", "bench"), src("f", "fuzz"), src("z", "size"), src("c", "compile"),
                                src("lite", "compile")]});
    let ok = json!({"id": "runtime", "title": "Runtime", "note": "Warm.", "against": {"source": "rust", "name": "Rust"},
                    "sources": [{"source": "ts", "name": "TypeScript", "metric": "instructions-opt"},
                                {"source": "ts", "name": "TypeScript no-opt"}, {"source": "go"}]});
    let abi = json!({"id": "c-abi", "title": "Core",
                     "against": {"source": "rust", "name": "Direct", "keys": "ffi/core/**"},
                     "sources": [{"source": "rust", "name": "C ABI", "keys": "ffi/abi/**"}]});
    let side = |source: &str, name: &str, metric: &str, keys: Option<&str>| json!({"source": source, "name": name, "metric": metric, "keys": keys});

    let c = config(&with(&doc, "comparison", json!([ok, abi])).to_string()).unwrap();
    assert_eq!(
        Value::from(c.comparisons),
        json!([
            {"id": "runtime", "kind": "bench", "title": "Runtime", "note": "Warm.",
             "against": side("rust", "Rust", "instructions", None),
             "sources": [side("ts", "TypeScript", "instructions-opt", None),
                         side("ts", "TypeScript no-opt", "instructions", None),
                         side("go", "GO", "instructions", None)]},
            {"id": "c-abi", "kind": "bench", "title": "Core", "note": null,
             "against": side("rust", "Direct", "instructions", Some("ffi/core/**")),
             "sources": [side("rust", "C ABI", "instructions", Some("ffi/abi/**"))]},
        ])
    );

    // Of sizes, `bytes` unless a side says otherwise, such as a target's.
    let sizes = json!({"id": "size", "title": "Size", "against": {"source": "z", "name": "all"},
                       "sources": [{"source": "z", "name": "wasm", "metric": "bytes@wasm32"}]});
    let c = config(&with(&doc, "comparison", json!([sizes])).to_string()).unwrap();
    assert_eq!(c.comparisons[0]["kind"], "size");
    assert_eq!(c.comparisons[0]["against"], side("z", "all", "bytes", None));
    assert_eq!(c.comparisons[0]["sources"], json!([side("z", "wasm", "bytes@wasm32", None)]));

    // Of compile times, on GitHub's runners unless a side says otherwise.
    let builds = json!({"id": "builds", "title": "Builds", "against": {"source": "c", "name": "all"},
                        "sources": [{"source": "lite", "name": "less"}]});
    let c = config(&with(&doc, "comparison", json!([builds])).to_string()).unwrap();
    assert_eq!(c.comparisons[0]["kind"], "compile");
    assert_eq!(c.comparisons[0]["sources"], json!([side("lite", "less", "seconds@github-hosted", None)]));

    for c in [
        json!([with(&ok, "id", Value::Null)]),
        json!([with(&ok, "id", json!("Runtime"))]),
        json!([ok, with(&abi, "id", json!("runtime"))]), // an id twice
        json!([with(&ok, "title", Value::Null)]),
        json!([with(&ok, "note", json!(1))]),
        json!([with(&ok, "against", Value::Null)]),
        json!([with(&ok, "against", json!({"source": "f"}))]), // not of a kind that is compared
        json!([with(&ok, "sources", json!([{"source": "z"}]))]), // a size over a benchmark
        json!([with(&ok, "sources", json!([{"source": "c"}]))]), // a compile time over one
        json!([with(&ok, "against", json!({"source": "x"}))]), // no such source
        json!([with(&ok, "sources", Value::Null)]),
        json!([with(&ok, "sources", json!([]))]),
        json!([with(&ok, "sources", json!(["ts"]))]),
        json!([with(&ok, "sources", json!([{"source": "f"}]))]),
        json!([with(&ok, "sources", json!([{"source": "ts", "metric": ""}]))]),
        json!([with(&ok, "sources", json!([{"source": "go", "name": "Rust"}]))]), // a name twice
        json!([with(&ok, "sources", json!([{"source": "ts"}, {"source": "ts", "metric": "ns"}]))]), // both the source's title
        json!([with(&ok, "sources", json!([{"source": "rust", "name": "Same"}]))]), // the same benchmarks
        json!([with(&abi, "sources", json!([{"source": "rust", "keys": "ffi/abi"}]))]), // no wildcard
        json!([with(&abi, "sources", json!([{"source": "rust", "keys": "**/abi/**"}]))]), // two `**`
        json!([with(&abi, "sources", json!([{"source": "rust", "keys": "ffi/a*b*"}]))]), // two `*` in a segment
    ] {
        assert!(config(&with(&doc, "comparison", c.clone()).to_string()).is_err(), "{c}");
    }
}

#[test]
fn bad_component() {
    let doc = json!({"repo": [{"name": "r", "url": "u", "default_branch": "main", "tag": TAG}],
                     "source": [{"id": "s", "kind": "bench", "title": "t", "repo": "r", "branch": "b", "path": "p"}]});
    let ok = json!({"id": "c", "type": "binary", "match": {"s": ["**"]}});
    assert!(config(&with(&doc, "component", json!([ok])).to_string()).is_ok());
    for c in [
        json!([with(&ok, "id", json!("C"))]),
        json!([with(&ok, "type", json!("app"))]),
        json!([with(&ok, "type", Value::Null)]),
        json!([with(&ok, "match", json!({"x": ["**"]}))]), // no such source
        json!([with(&ok, "match", json!({"s": []}))]),
        json!([with(&ok, "match", json!({"s": ["a**"]}))]), // `**` is a whole segment
        json!([with(&ok, "match", Value::Null)]),
        json!([with(&ok, "project", json!("lox"))]), // no such project
        json!([ok, ok]),                             // duplicate
    ] {
        assert!(config(&with(&doc, "component", c.clone()).to_string()).is_err(), "{c}");
    }
}

#[test]
fn roles() {
    let f = fixture();
    let src = |id: &str, catalog: &str| {
        format!(
            "  - {{id: {id}, kind: conformance, matrix: wire, title: S, repo: r, branch: reports, path: roles.json, features: suite/{catalog}}}\n"
        )
    };
    let srcs = [("roles", "roles.yaml"), ("norole", "parts.yaml"), ("badrole", "bad-role.yaml")];
    let o = f.opts("out-roles", &srcs.map(|(id, c)| src(id, c)).concat(), "roles.yaml");
    assert_eq!(collect::run(&o, None), 0);
    for (id, reason) in [("norole", "half's role kernel isn't in the catalog"), ("badrole", "feature nope isn't in")] {
        let (entry, _) = load(&o.out, id);
        assert_eq!(entry["status"], "unpublished");
        assert!(entry["reason"].as_str().unwrap().contains(reason), "{entry}");
    }
    let idx = load(&o.out, "roles").1.unwrap();
    assert_eq!(
        idx["roles"],
        json!({"core": {"title": "Core", "description": null, "features": ["classes", "closures"], "replaces": ["kernel"]}})
    );
    let shard = chunk(&o.out, &idx["versions"][0]["shard"]);
    assert_eq!(shard["roles"], json!({"half": "core"}));
    let rows = chunk(&o.out, &idx["cycles"].as_array().unwrap().last().unwrap()["chunk"]);
    let value = |k: &str, m: &str| {
        let at = idx["metrics"].as_array().unwrap().iter().position(|x| x["key"] == k && x["metric"] == m)?;
        Some(rows["values"][at][0].clone())
    };
    assert_eq!(value("half/closures", "verdict"), Some(json!("proven")));
    assert_eq!(value("half/classes", "verdict"), None);
    assert_eq!(value("half/strings", "verdict"), Some(json!("n/a")));
    assert_eq!(value("half/maps", "out-of-role"), Some(json!(true)));
    assert_eq!(value("whole/strings", "verdict"), None);
    // Other kinds have none.
    assert_eq!(load(&o.out, "bench").1.unwrap()["roles"], Value::Null);
}

#[test]
fn catalog_tests_decide() {
    let f = fixture();
    let src = |id: &str, catalog: &str| {
        format!(
            "  - {{id: {id}, kind: conformance, matrix: wire, title: S, repo: r, branch: reports, path: claims.json, features: suite/{catalog}}}\n"
        )
    };
    let srcs = [
        ("suite", "catalog.yaml"),
        ("nosuite", "no-suite.yaml"),
        ("other", "other.yaml"),
        ("anon", "anonymous.yaml"),
        ("toml", "catalog.toml"),
        ("since", "since.yaml"),
        ("rename", "rename.yaml"),
        ("clash", "clash.yaml"),
        ("parts", "parts.yaml"),
        ("orphan", "orphan.yaml"),
    ];
    let o = f.opts("out-suite", &srcs.map(|(id, c)| src(id, c)).concat(), "suite.yaml");
    assert_eq!(collect::run(&o, None), 0);
    for (id, reason) in [
        ("nosuite", "suite/nope.json"),
        ("other", "project \"other\"'s, not lox's"),
        ("anon", "no `project`"),
        ("toml", "TOML"),
        ("since", "`since` 9.9 isn't a release"),
        ("clash", "claims both closures and strings, which are strings"),
        ("orphan", "its parent core isn't in the catalog"),
    ] {
        let (entry, _) = load(&o.out, id);
        assert_eq!(entry["status"], "unpublished");
        assert!(entry["reason"].as_str().unwrap().contains(reason), "{entry}");
    }
    let idx = load(&o.out, "suite").1.unwrap();
    // The index keeps `tests` as written.
    assert_eq!(idx["features"]["strings"]["tests"], json!(["t/*"]));
    assert!(idx["features"]["strings"].get("required").is_none());
    assert_eq!(idx["features"]["strings"]["since"], "0.1.0");
    assert_eq!(
        (&idx["features"]["maps"]["since"], &idx["features"]["maps"]["replaces"]),
        (&json!("unreleased"), &json!(["dicts"]))
    );
    // cl3 is checked against 0.1.0: `sets` is `n/a`; `maps`, claimed, is flagged `premature`.
    let last = |idx: &Value, k: &str, m: &str| {
        let at = idx["metrics"].as_array().unwrap().iter().position(|x| x["key"] == k && x["metric"] == m)?;
        let chunk = chunk(&o.out, &idx["cycles"].as_array().unwrap().last().unwrap()["chunk"]);
        chunk["values"][at].as_array().unwrap().last().cloned()
    };
    assert_eq!(last(&idx, "clox[target=x86]/sets", "verdict"), Some(json!("n/a")));
    assert_eq!(last(&idx, "clox[target=x86]/maps", "premature"), Some(json!(true)));
    assert_eq!(last(&idx, "clox[target=x86]/strings", "premature"), None);
    let shard = chunk(&o.out, &idx["versions"].as_array().unwrap().last().unwrap()["shard"]);
    assert_eq!(shard["against"], json!({"clox[target=x86]": "0.1.0"}));
    // `strings` is supported with no `requires` at cl2, but names none of its tests.
    let col = "clox[target=x86]";
    let shard = chunk(&o.out, &idx["versions"][1]["shard"]);
    assert_eq!(shard["subjects"][col]["strings"]["absent"], json!(["t/a", "t/b"]));
    let at = idx["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .position(|m| m["key"] == format!("{col}/strings") && m["metric"] == "verdict")
        .unwrap();
    let values = &chunk(&o.out, &idx["cycles"].as_array().unwrap().last().unwrap()["chunk"])["values"][at];
    assert!(values.as_array().unwrap().iter().all(|v| *v != "proven"), "{values}");

    // `closures` is read as `closures2`, with its history; `classes` and `maps` aren't in the catalog.
    let idx = load(&o.out, "rename").1.unwrap();
    let fs = idx["features"].as_object().unwrap();
    assert_eq!(fs.keys().collect::<Vec<_>>(), ["classes", "closures2", "maps", "strings"]);
    assert_eq!(
        fs.values().map(|f| f["retired"].clone()).collect::<Vec<_>>(),
        json!([true, false, true, false]).as_array().unwrap().clone()
    );
    assert!(idx["metrics"].as_array().unwrap().iter().all(|m| !m["key"].as_str().unwrap().ends_with("/closures")));
    let at = idx["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .position(|m| m["key"] == format!("{col}/closures2") && m["metric"] == "verdict")
        .unwrap();
    let values = &chunk(&o.out, &idx["cycles"].as_array().unwrap().last().unwrap()["chunk"])["values"][at];
    assert_eq!(values.as_array().unwrap().last().unwrap(), "regressed", "{values}");

    // `core` rolls up from its required parts, `classes` being optional: partial, proven, then regressed.
    let idx = load(&o.out, "parts").1.unwrap();
    assert_eq!(
        (&idx["features"]["core/classes"]["parent"], &idx["features"]["core/classes"]["optional"]),
        (&json!("core"), &json!(true))
    );
    let series = |k: &str, m: &str| -> Vec<Value> {
        let at = idx["metrics"].as_array().unwrap().iter().position(|x| x["key"] == k && x["metric"] == m).unwrap();
        let cycles = idx["cycles"].as_array().unwrap();
        cycles.iter().flat_map(|c| chunk(&o.out, &c["chunk"])["values"][at].as_array().unwrap().clone()).collect()
    };
    assert_eq!(
        series(&format!("{col}/core"), "verdict"),
        json!(["partial", "proven", "regressed"]).as_array().unwrap().clone()
    );
    assert!(
        idx["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| !(m["key"] == format!("{col}/core") && m["metric"] == "state"))
    );
    let shard = chunk(&o.out, &idx["versions"][2]["shard"]);
    assert_eq!(shard["parts"][col]["core"], json!({"proven": ["core/strings"], "missing": ["core/closures"]}));
}
