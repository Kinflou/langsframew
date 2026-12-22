//! The bench gate (docs/setting-up/benchmarks.md "Gating pull requests"): a
//! pull request's bench report against its base's, by the limits the base's
//! ledger names, with the entries the pull request adds to the ledger as the
//! costs it accepts.
//!
//! Each value of a limited metric is compared with the base's. One that grew
//! by more than its limit fails, unless an `accepted` entry the pull request
//! adds covers it. A benchmark the base had and the head doesn't run fails,
//! unless a `removed` entry says so; with `renamed_to`, it's compared under
//! its new id. A new benchmark is recorded only. The ledger is append-only,
//! and the entries already on the base are history: they loosen nothing.
//! Until the base's ledger names limits the gate isn't in force: everything
//! is recorded, and the head's ledger only has to be readable.

//
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

//
use super::{annotate, cell, in_repo};
use crate::Result;
use crate::collect::catalog::{self, Limits};
use crate::collect::config::{parse_config, tables};
use crate::collect::steps::change;
use crate::collect::{Key, normalise};

//
use serde_json::{Map, Value};

#[derive(clap::Args)]
pub struct Args {
    /// This pull request's number: the only one its new ledger entries may name.
    #[arg(long)]
    pub pr: i64,

    /// The base's bench report; without it, nothing is compared.
    #[arg(long)]
    pub base: Option<PathBuf>,

    /// The head's bench report.
    #[arg(long)]
    pub head: PathBuf,

    /// The base's ledger: its limits apply, and its entries are history. A missing file is none.
    #[arg(long)]
    pub base_ledger: Option<PathBuf>,

    /// The head's ledger, in the repository. A missing file is an empty ledger.
    #[arg(long)]
    pub ledger: PathBuf,

    /// Write the summary here, as Markdown (such as `$GITHUB_STEP_SUMMARY`).
    #[arg(long)]
    pub markdown: Option<PathBuf>,
}

/// A report's numbers: `(bench, metric)` → value.
type Values = BTreeMap<Key, f64>;

/// A ledger as the gate reads it: its limits, and its entries as written.
#[derive(Default)]
struct Ledger {
    limits: Option<Limits>,
    entries: Vec<(&'static str, Map<String, Value>)>,
}

/// One of this pull request's entries, checked.
enum Added {
    Accepted { bench: String, metric: String, max: f64, reason: String },
    Removed { bench: String, renamed_to: Option<String>, reason: String },
}

/// Where a problem is, for its annotation.
enum At {
    Report,
    Ledger,
    /// One of this pull request's entries: its table and bench.
    Entry(&'static str, String),
}

struct Problem {
    bench: Option<String>,
    metric: Option<String>,
    message: String,
    at: At,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match (&self.bench, &self.metric) {
            (Some(b), Some(m)) => write!(f, "`{b}` ({m}): ")?,
            (Some(b), None) => write!(f, "`{b}`: ")?,
            (None, Some(m)) => write!(f, "`{m}`: ")?,
            (None, None) => {}
        }

        f.write_str(&self.message)
    }
}

fn problem(bench: Option<&str>, metric: Option<&str>, at: At, message: impl Into<String>) -> Problem {
    Problem { bench: bench.map(String::from), metric: metric.map(String::from), message: message.into(), at }
}

enum Verdict {
    /// Nothing on the base to compare with: a new benchmark, or a base of 0.
    New,
    Within,
    Accepted {
        max: f64,
        reason: String,
    },
    Fails,
}

/// A limited metric's value on the head, against the base's.
struct Row {
    bench: String,
    metric: String,
    base: Option<f64>,
    head: f64,
    change: Option<f64>,
    /// Its id on the base, when this pull request renames it.
    was: Option<String>,
    verdict: Verdict,
}

/// A benchmark this pull request removes or renames.
struct Gone {
    bench: String,
    renamed_to: Option<String>,
    reason: String,
}

/// The gate's findings.
struct Gate {
    /// Why nothing is compared, when it isn't.
    idle: Option<&'static str>,
    limits: Limits,
    rows: Vec<Row>,
    gone: Vec<Gone>,
    /// The values of metrics without a limit, `(key, base, head)`: recorded, never gated.
    ungated: Vec<(Key, Option<f64>, f64)>,
    problems: Vec<Problem>,
}

/// Run the gate: the summary to `--markdown`, annotations under GitHub
/// Actions, and each problem to stderr; it fails when there's any.
pub fn main(a: &Args) -> Result<()> {
    let head = values(&a.head)?;
    let base = a.base.as_deref().map(values).transpose()?;
    let text = read(&a.ledger)?;
    let base_text = a.base_ledger.as_deref().map(read).transpose()?.flatten();
    let ledger = in_repo(&a.ledger);
    let g = judge(base.as_ref(), &head, base_text.as_deref(), text.as_deref(), &ledger, a.pr);

    if let Some(path) = &a.markdown {
        std::fs::write(path, markdown(&g, &ledger, a.pr)).map_err(|e| format!("{}: {e}", path.display()))?;
    }

    annotations(&g, &ledger, text.as_deref());
    for p in &g.problems {
        eprintln!("{p}");
    }

    match g.problems.len() {
        0 => Ok(()),
        n => Err(format!("the bench gate fails: {n} problem{}", if n == 1 { "" } else { "s" })),
    }
}

/// A bench report's numbers (DATA.md "bench", either format).
fn values(path: &Path) -> Result<Values> {
    let at = |e: String| format!("{}: {e}", path.display());
    let raw = std::fs::read(path).map_err(|e| at(e.to_string()))?;
    let report: Value = serde_json::from_slice(&raw).map_err(|e| at(e.to_string()))?;
    let norm = normalise::bench(&report).map_err(at)?;

    Ok(norm.rows.into_iter().filter_map(|(k, r)| Some((k, r.value.as_f64()?))).collect())
}

/// A file's text, or None when there's no such file.
fn read(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// A ledger's text, parsed. The head's must also be one the collector reads,
/// with nothing in it the collector would ignore.
fn ledger(path: &str, text: &str, head: bool) -> Result<Ledger> {
    let doc = parse_config(path, text)?;
    if !doc.is_object() && !doc.is_null() {
        return Err("it isn't a mapping of `limits`, `accepted` and `removed`".into());
    }

    if head {
        let keys = doc.as_object().into_iter().flat_map(|d| d.keys());
        if let Some(k) = keys.into_iter().find(|k| !matches!(k.as_str(), "limits" | "accepted" | "removed")) {
            return Err(format!("unknown key `{k}`"));
        }

        catalog::normalise_ledger(&doc)?;
    }

    let mut entries = Vec::new();
    for table in ["accepted", "removed"] {
        entries.extend(tables(&doc, table)?.into_iter().map(|e| (table, e.clone())));
    }

    Ok(Ledger { limits: catalog::limits(&doc)?, entries })
}

/// A field's text, when it's a non-blank string.
fn field<'a>(e: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    e.get(key).and_then(Value::as_str).filter(|s| !s.trim().is_empty())
}

/// `a`, `b` and `c`, each in backticks.
fn listed(keys: &[&str]) -> String {
    let ticked: Vec<String> = keys.iter().map(|k| format!("`{k}`")).collect();

    match ticked.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, init)) => format!("{} and {last}", init.join(", ")),
    }
}

/// One of this pull request's entries, checked: its keys, its `pr` and its
/// reason, and for an acceptance a limited metric and a cap above its limit.
fn added(table: &'static str, e: &Map<String, Value>, pr: i64, limits: &Limits) -> Result<Added> {
    let (required, optional): (&[&str], &[&str]) = match table {
        "accepted" => (&["pr", "bench", "metric", "max_percent", "reason"], &[]),
        _ => (&["pr", "bench", "reason"], &["renamed_to"]),
    };
    let missing: Vec<&str> = required.iter().copied().filter(|k| !e.contains_key(*k)).collect();
    let unknown: Vec<&str> =
        e.keys().map(String::as_str).filter(|k| !required.contains(k) && !optional.contains(k)).collect();
    if !missing.is_empty() || !unknown.is_empty() {
        let a = if table == "accepted" { "an" } else { "a" };
        let may = if optional.is_empty() { String::new() } else { format!(" (and may have {})", listed(optional)) };
        let wrong: Vec<String> = [("missing", &missing), ("unknown", &unknown)]
            .into_iter()
            .filter(|(_, ks)| !ks.is_empty())
            .map(|(what, ks)| format!("{what} {}", listed(ks)))
            .collect();

        return Err(format!("{a} `{table}` entry needs {}{may}: {}", listed(required), wrong.join("; ")));
    }

    let Some(bench) = field(e, "bench") else { return Err("`bench` must be a benchmark id".into()) };
    if e["pr"].as_i64() != Some(pr) {
        return Err(format!(
            "`pr: {}`, but this is pull request {pr}: an entry only counts in the pull request that adds it",
            e["pr"]
        ));
    }

    let Some(reason) = field(e, "reason") else { return Err("`reason` must say why".into()) };
    if table == "removed" {
        let renamed_to = match e.get("renamed_to") {
            None => None,
            Some(_) => Some(field(e, "renamed_to").ok_or("`renamed_to` must be a benchmark id")?.to_string()),
        };

        return Ok(Added::Removed { bench: bench.into(), renamed_to, reason: reason.into() });
    }

    let Some(metric) = field(e, "metric") else { return Err("`metric` must name a metric".into()) };
    let Some(limit) = limits.get(metric) else {
        return Err(format!("`{metric}` has no limit in the base's ledger, so nothing of it needs accepting"));
    };
    let Some(max) = e["max_percent"].as_f64().filter(|m| m > limit) else {
        return Err(format!("`max_percent` must be a number above the limit ({limit}%), not {}", e["max_percent"]));
    };

    Ok(Added::Accepted { bench: bench.into(), metric: metric.into(), max, reason: reason.into() })
}

/// Nothing compared, for `why`: every value is recorded.
fn idle(why: &'static str, base: Option<&Values>, head: &Values, problems: Vec<Problem>) -> Gate {
    let ungated = head.iter().map(|(k, &h)| (k.clone(), base.and_then(|b| b.get(k)).copied(), h)).collect();

    Gate { idle: Some(why), limits: Limits::new(), rows: Vec::new(), gone: Vec::new(), ungated, problems }
}

/// Judge `head` against `base` by the base's ledger. The ledgers are their
/// texts, None where there's no file; `path` is the head's.
fn judge(
    base: Option<&Values>,
    head: &Values,
    base_ledger: Option<&str>,
    head_ledger: Option<&str>,
    path: &str,
    pr: i64,
) -> Gate {
    let mut problems = Vec::new();

    let based = match base_ledger.map(|t| ledger(path, t, false)) {
        None => Ledger::default(),
        Some(Ok(l)) => l,
        Some(Err(e)) => {
            problems.push(problem(None, None, At::Ledger, format!("the base's ledger doesn't parse: {e}")));

            Ledger::default()
        }
    };

    // None when it doesn't parse: then its entries aren't checked, but the values still are.
    let headed = match head_ledger.map(|t| ledger(path, t, true)) {
        None => Some(Ledger::default()),
        Some(Ok(l)) => Some(l),
        Some(Err(e)) => {
            problems.push(problem(None, None, At::Ledger, format!("the ledger doesn't parse: {e}")));

            None
        }
    };

    // A limit on a metric the head doesn't report, such as a misspelt one, would gate nothing.
    for m in headed.iter().flat_map(|l| l.limits.iter().flatten()).map(|(m, _)| m) {
        if !head.keys().any(|(_, reported)| reported == m) {
            let message = "the ledger limits it, but the head's report has no such metric";
            problems.push(problem(None, Some(m), At::Ledger, message));
        }
    }

    let Some(limits) = based.limits.clone() else {
        return idle("the base's ledger names no limits yet", base, head, problems);
    };

    // This pull request's entries: the head's that the base hasn't. The base's are history.
    let mut accepted: BTreeMap<Key, (f64, String)> = BTreeMap::new();
    let mut removed: BTreeMap<String, (Option<String>, String)> = BTreeMap::new();
    if let Some(headed) = &headed {
        for (table, e) in &based.entries {
            if !headed.entries.iter().any(|(t, h)| t == table && h == e) {
                let a = if *table == "accepted" { "an" } else { "a" };
                let pr = e.get("pr").map_or_else(|| "?".to_string(), Value::to_string);
                let message = format!(
                    "the ledger is append-only: this pull request changes or removes {a} `{table}` entry the base has (PR {pr})"
                );
                problems.push(problem(field(e, "bench"), None, At::Ledger, message));
            }
        }

        for (table, e) in &headed.entries {
            if based.entries.iter().any(|(t, b)| t == table && b == e) {
                continue;
            }

            let bench = field(e, "bench");
            let at = || bench.map_or(At::Ledger, |b| At::Entry(table, b.to_string()));
            let twice = "this pull request has two entries for it";
            match added(table, e, pr, &limits) {
                Err(message) => problems.push(problem(bench, field(e, "metric"), at(), message)),
                Ok(Added::Accepted { bench, metric, max, reason }) => match accepted.entry((bench, metric)) {
                    Entry::Vacant(v) => _ = v.insert((max, reason)),
                    Entry::Occupied(o) => problems.push(problem(Some(&o.key().0), Some(&o.key().1), at(), twice)),
                },
                Ok(Added::Removed { bench, renamed_to, reason }) => match removed.entry(bench) {
                    Entry::Vacant(v) => _ = v.insert((renamed_to, reason)),
                    Entry::Occupied(o) => problems.push(problem(Some(o.key()), None, at(), twice)),
                },
            }
        }
    }

    let Some(base) = base else {
        let message = "the base has no bench report to compare with";
        for (b, m) in accepted.keys() {
            problems.push(problem(Some(b), Some(m), At::Entry("accepted", b.clone()), message));
        }
        for b in removed.keys() {
            problems.push(problem(Some(b), None, At::Entry("removed", b.clone()), message));
        }

        return idle("the base has no bench report", None, head, problems);
    };

    let limited = |(_, m): &Key| limits.contains_key(m);
    let benches =
        |v: &Values| -> BTreeSet<String> { v.keys().filter(|k| limited(k)).map(|(b, _)| b.clone()).collect() };
    let (on_base, on_head) = (benches(base), benches(head));

    // What this pull request removes, and renames: each new id to its old one.
    let mut renamed: BTreeMap<String, String> = BTreeMap::new();
    let mut gone = Vec::new();
    for (old, (renamed_to, reason)) in &removed {
        let mut fault = |message: String| {
            problems.push(problem(Some(old), None, At::Entry("removed", old.clone()), message));
        };
        if !on_base.contains(old) {
            fault("removed, but the base has no benchmark with this id".into());
            continue;
        }
        if on_head.contains(old) {
            fault("removed, but the head still runs it".into());
            continue;
        }

        gone.push(Gone { bench: old.clone(), renamed_to: renamed_to.clone(), reason: reason.clone() });
        let Some(new) = renamed_to else { continue };
        if !on_head.contains(new) {
            fault(format!("`renamed_to: {new}`, but the head runs no benchmark with that id"));
        } else if on_base.contains(new) {
            fault(format!("`renamed_to: {new}`, but the base already had that id: a rename is to a new one"));
        } else if let Some(other) = renamed.get(new) {
            fault(format!("`renamed_to: {new}`, and so is `{other}`"));
        } else {
            renamed.insert(new.clone(), old.clone());
        }
    }

    for b in on_base.difference(&on_head).filter(|b| !removed.contains_key(*b)) {
        let message = "the base has this benchmark and the head doesn't run it: if that's intended, \
                       say so with a `removed` entry (with `renamed_to` for a rename)";
        problems.push(problem(Some(b), None, At::Report, message));
    }

    let mut used = BTreeSet::new();
    let mut rows = Vec::new();
    for ((bench, metric), &now) in head.iter().filter(|(k, _)| limited(k)) {
        let was = renamed.get(bench).cloned();
        let before = base.get(&(was.clone().unwrap_or_else(|| bench.clone()), metric.clone())).copied();
        let change = before.and_then(|b| change(b, now));
        let limit = limits[metric];
        let from = was.as_ref().map_or(String::new(), |w| format!(" from `{w}`"));
        let verdict = match change {
            None => Verdict::New,
            Some(p) if p <= limit => Verdict::Within,
            Some(p) => match accepted.get(&(bench.clone(), metric.clone())) {
                None => {
                    let message = format!(
                        "grew {p:+.2}%{from}, beyond the limit ({limit}%), and this pull request doesn't accept it"
                    );
                    problems.push(problem(Some(bench), Some(metric), At::Report, message));

                    Verdict::Fails
                }
                Some((max, reason)) => {
                    used.insert((bench.clone(), metric.clone()));
                    if p <= *max {
                        Verdict::Accepted { max: *max, reason: reason.clone() }
                    } else {
                        let message = format!("grew {p:+.2}%{from}, beyond the {max}% this pull request accepts");
                        problems.push(problem(
                            Some(bench),
                            Some(metric),
                            At::Entry("accepted", bench.clone()),
                            message,
                        ));

                        Verdict::Fails
                    }
                }
            },
        };

        rows.push(Row { bench: bench.clone(), metric: metric.clone(), base: before, head: now, change, was, verdict });
    }

    // A benchmark the head still runs, or runs renamed, keeps each limited metric it had.
    for (b, m) in base.keys().filter(|k| limited(k)) {
        let now = if on_head.contains(b) {
            b
        } else if let Some((new, _)) = renamed.iter().find(|(_, old)| *old == b) {
            new
        } else {
            continue;
        };

        if !head.contains_key(&(now.clone(), m.clone())) {
            let message = if now == b {
                "the head runs it without this metric".into()
            } else {
                format!("renamed to `{now}`, which hasn't this metric")
            };
            problems.push(problem(Some(b), Some(m), At::Report, message));
        }
    }

    // An acceptance this pull request didn't need would record a cost it didn't pay.
    for (b, m) in accepted.keys().filter(|k| !used.contains(*k)) {
        let message = match rows.iter().find(|r| r.bench == *b && r.metric == *m) {
            None => "accepted, but the head doesn't report it".into(),
            Some(Row { verdict: Verdict::New, .. }) => {
                "accepted, but there's nothing on the base to compare it with".into()
            }
            Some(_) => format!(
                "accepted, but it didn't grow beyond the limit ({}%): remove the entry, the ledger records only costs that were paid",
                limits[m]
            ),
        };
        problems.push(problem(Some(b), Some(m), At::Entry("accepted", b.clone()), message));
    }

    let ungated =
        head.iter().filter(|(k, _)| !limited(k)).map(|(k, &h)| (k.clone(), base.get(k).copied(), h)).collect();

    Gate { idle: None, limits, rows, gone, ungated, problems }
}

/// A value with its thousands grouped, to a tenth at most (`48,211`, `15,300.4`).
fn number(v: f64) -> String {
    let tenths = format!("{v:.1}");
    let s = tenths.strip_suffix(".0").unwrap_or(&tenths);
    let (int, frac) = s.split_once('.').map_or((s, None), |(i, f)| (i, Some(f)));
    let (sign, digits) = int.strip_prefix('-').map_or(("", int), |d| ("-", d));
    let groups: Vec<&str> =
        digits.as_bytes().rchunks(3).rev().map(|g| std::str::from_utf8(g).expect("ASCII digits")).collect();

    format!("{sign}{}{}", groups.join(","), frac.map_or(String::new(), |f| format!(".{f}")))
}

/// A row's change, for a table.
fn shown(change: Option<f64>, base: Option<f64>, head: f64) -> String {
    match change {
        None if base.is_none() => "new".into(),
        None => "–".into(),
        Some(_) if base == Some(head) => "=".into(),
        Some(p) => format!("{p:+.2}%"),
    }
}

/// A row's bench, and its id on the base when it was renamed.
fn named(r: &Row) -> String {
    match &r.was {
        Some(w) => format!("`{}` (was `{w}`)", r.bench),
        None => format!("`{}`", r.bench),
    }
}

/// The summary: the verdict, the failures and how to accept them, then every value.
fn markdown(g: &Gate, ledger: &str, pr: i64) -> String {
    let n = |count: usize, what: &str| format!("{count} {what}{}", if count == 1 { "" } else { "s" });
    let accepted: Vec<&Row> = g.rows.iter().filter(|r| matches!(r.verdict, Verdict::Accepted { .. })).collect();
    // A table's head and its alignment row, after a blank line.
    let table = |md: &mut Vec<String>, [head, align]: [&str; 2]| md.extend(["", head, align].map(String::from));
    const VALUES: [&str; 2] = ["| Benchmark | Metric | Base | Head | Change |", "|---|---|---:|---:|---:|"];

    let mut md = vec!["## Bench gate".to_string(), String::new()];
    md.push(match (g.problems.len(), g.idle) {
        (0, Some(why)) => format!("**The gate passes**: {why}, so nothing is compared."),
        (0, None) if accepted.is_empty() => "**The gate passes**: nothing grew beyond its limit.".into(),
        (0, None) => {
            format!("**The gate passes**, with {} this pull request accepts.", n(accepted.len(), "regression"))
        }
        (count, _) => format!("**The gate fails**: {}, listed below.", n(count, "problem")),
    });

    match g.idle {
        Some(why) if !g.problems.is_empty() => md.push(format!("Nothing is compared: {why}.")),
        Some(_) => {}
        None => {
            let limits: Vec<String> = g.limits.iter().map(|(m, l)| format!("`{m}` {l}%")).collect();
            let compared: Vec<&Row> = g.rows.iter().filter(|r| r.change.is_some()).collect();
            let changed = compared.iter().filter(|r| r.base != Some(r.head)).count();
            let new = g.rows.len() - compared.len();
            md.push(format!(
                "Limits, from the base's ledger: {}. Of {} compared, {changed} changed; {new} {} new; {} {} removed or renamed.",
                limits.join(", "),
                n(compared.len(), "value"),
                if new == 1 { "is" } else { "are" },
                n(g.gone.len(), "benchmark"),
                if g.gone.len() == 1 { "is" } else { "are" },
            ));
        }
    }

    if !g.problems.is_empty() {
        md.extend(["", "### Failures", ""].map(String::from));
        md.extend(g.problems.iter().map(|p| format!("- {p}")));

        let failing: Vec<&Row> = g.rows.iter().filter(|r| matches!(r.verdict, Verdict::Fails)).collect();
        if !failing.is_empty() {
            md.push(String::new());
            md.push(format!(
                "If a cost is the price of the change, and reviewed as such, accept it by appending to `accepted` at the end of `{ledger}`:"
            ));
            md.extend(["", "```yaml"].map(String::from));
            for r in failing {
                let cap = (r.change.unwrap_or_default() * 100.0).ceil() / 100.0;
                let bench = serde_json::to_string(&r.bench).expect("a string");
                md.push(format!("  - pr: {pr}\n    bench: {bench}\n    metric: {}\n    max_percent: {cap}", r.metric));
                md.push("    reason: \"<why this cost is the price of the change>\"".into());
            }
            md.push("```".into());
        }
    }

    if !accepted.is_empty() {
        md.extend(
            ["", "### Accepted regressions", "", &format!("Accepted by this pull request in `{ledger}`.")]
                .map(String::from),
        );
        table(
            &mut md,
            [
                "| Benchmark | Metric | Base | Head | Change | Accepted up to | Reason |",
                "|---|---|---:|---:|---:|---:|---|",
            ],
        );
        for r in accepted {
            let Verdict::Accepted { max, reason } = &r.verdict else { continue };
            let base = r.base.map_or(String::new(), number);
            let change = shown(r.change, r.base, r.head);
            md.push(format!(
                "| {} | `{}` | {base} | {} | {change} | {max}% | {} |",
                named(r),
                r.metric,
                number(r.head),
                cell(reason)
            ));
        }
    }

    if !g.gone.is_empty() {
        md.extend(["", "### Removed and renamed benchmarks"].map(String::from));
        table(&mut md, ["| Benchmark | Now | Reason |", "|---|---|---|"]);
        for gone in &g.gone {
            let now = gone.renamed_to.as_ref().map_or("removed".to_string(), |n| format!("`{n}`"));
            md.push(format!("| `{}` | {now} | {} |", gone.bench, cell(&gone.reason)));
        }
    }

    if !g.rows.is_empty() {
        let note = "Changed first, the largest rise first; then the rest, and the new.";
        md.extend(["", "### Gated values", "", note].map(String::from));
        table(&mut md, VALUES);

        let mut rows: Vec<&Row> = g.rows.iter().collect();
        let order = |r: &Row| match r.change {
            None => (2, 0.0),
            Some(p) if r.base == Some(r.head) => (1, -p),
            Some(p) => (0, -p),
        };
        rows.sort_by(|a, b| order(a).partial_cmp(&order(b)).expect("finite changes"));
        for r in rows {
            let change = shown(r.change, r.base, r.head);
            let change = match r.verdict {
                Verdict::Fails => format!("**{change}** :x:"),
                Verdict::Accepted { .. } => format!("{change} (accepted)"),
                _ => change,
            };
            let base = r.base.map_or(String::new(), number);
            md.push(format!("| {} | `{}` | {base} | {} | {change} |", named(r), r.metric, number(r.head)));
        }
    }

    if !g.ungated.is_empty() {
        let what = if g.idle.is_some() { "Recorded" } else { "Not gated, without a limit" };
        md.extend(["".into(), format!("<details><summary>{what}: {}</summary>", n(g.ungated.len(), "value"))]);
        table(&mut md, VALUES);
        for ((bench, metric), base, head) in &g.ungated {
            let change = shown(base.and_then(|b| change(b, *head)), *base, *head);
            let base = base.map_or(String::new(), number);
            md.push(format!("| `{bench}` | `{metric}` | {base} | {} | {change} |", number(*head)));
        }
        md.extend(["", "</details>"].map(String::from));
    }

    md.join("\n") + "\n"
}

/// The line, from 1, of the last entry of `table` naming `bench` in a
/// ledger's text, written in block style (`bench:` on a line of its own).
fn line_of(text: &str, table: &str, bench: &str) -> Option<usize> {
    let mut within = false;
    let mut found = None;

    for (n, line) in text.lines().enumerate() {
        let code = line.split(" #").next().unwrap_or_default().trim_end();
        if code.is_empty() || code.starts_with('#') {
            continue;
        }

        if !code.starts_with([' ', '\t', '-']) {
            within = code.strip_suffix(':') == Some(table);
            continue;
        }

        let item = code.trim_start().trim_start_matches('-').trim_start();
        if within
            && let Some(v) = item.strip_prefix("bench:")
            && v.trim().trim_matches(['"', '\'']) == bench
        {
            found = Some(n + 1);
        }
    }

    found
}

/// The findings as annotations on the ledger's lines, under GitHub Actions.
fn annotations(g: &Gate, ledger: &str, text: Option<&str>) {
    let at = |table: &str, bench: &str| Some((ledger, text.and_then(|t| line_of(t, table, bench))));

    for r in &g.rows {
        let Verdict::Accepted { max, reason } = &r.verdict else { continue };
        let was = r.was.as_ref().map_or(String::new(), |w| format!(" (was {w})"));
        let (base, change) = (number(r.base.unwrap_or_default()), r.change.unwrap_or_default());
        let message = format!(
            "{}{was} ({}): {base} -> {} ({change:+.2}%, accepted up to {max}%): {reason}",
            r.bench,
            r.metric,
            number(r.head)
        );
        annotate("warning", at("accepted", &r.bench), "Accepted regression", &message);
    }

    for gone in &g.gone {
        let title =
            gone.renamed_to.as_ref().map_or("Benchmark removed".to_string(), |n| format!("Benchmark renamed to {n}"));
        annotate("notice", at("removed", &gone.bench), &title, &format!("{}: {}", gone.bench, gone.reason));
    }

    for p in &g.problems {
        let file = match &p.at {
            At::Report => None,
            At::Ledger => Some((ledger, None)),
            At::Entry(table, bench) => at(table, bench),
        };
        annotate("error", file, "Bench gate", &p.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Instruction counts.
    fn ir(vs: &[(&str, f64)]) -> Values {
        vs.iter().map(|(b, v)| ((b.to_string(), "instructions".to_string()), *v)).collect()
    }

    const LIMITS: &str = "limits: {instructions: 1}\n";

    /// The gate on pull request 7, against a base whose ledger is `LIMITS`.
    fn gate(base: &Values, head: &Values, ledger: &str) -> Vec<String> {
        problems(&judge(Some(base), head, Some(LIMITS), Some(ledger), "l.yaml", 7))
    }

    fn problems(g: &Gate) -> Vec<String> {
        g.problems.iter().map(ToString::to_string).collect()
    }

    fn with(table: &str, entry: &str) -> String {
        format!("{LIMITS}{table}:\n  - {entry}\n")
    }

    const GREW: &str =
        "`b` (instructions): grew +2.00%, beyond the limit (1%), and this pull request doesn't accept it";

    #[test]
    fn growth_beyond_the_limit_fails_unless_accepted() {
        // a +1% is within the limit, c is new.
        let (base, head) = (ir(&[("a", 100.0), ("b", 100.0)]), ir(&[("a", 101.0), ("b", 102.0), ("c", 5.0)]));
        assert_eq!(gate(&base, &head, LIMITS), [GREW]);

        let accept = |max: &str| {
            with("accepted", &format!("{{pr: 7, bench: b, metric: instructions, max_percent: {max}, reason: paid}}"))
        };
        assert_eq!(gate(&base, &head, &accept("2.5")), Vec::<String>::new());
        assert_eq!(
            gate(&base, &head, &accept("1.5")),
            ["`b` (instructions): grew +2.00%, beyond the 1.5% this pull request accepts"]
        );
    }

    #[test]
    fn entries_count_in_their_own_pull_request_only() {
        let (base, head) = (ir(&[("b", 100.0)]), ir(&[("b", 102.0)]));
        let old = with("accepted", "{pr: 6, bench: b, metric: instructions, max_percent: 3, reason: then}");

        // On the base it's history, and accepts nothing now.
        assert_eq!(problems(&judge(Some(&base), &head, Some(&old), Some(&old), "l.yaml", 7)), [GREW]);

        // Added now, it names another pull request.
        let pr6 = "`b` (instructions): `pr: 6`, but this is pull request 7: an entry only counts in the pull request that adds it";
        assert_eq!(gate(&base, &head, &old), [pr6, GREW]);

        // The base's entries stay, unchanged.
        let append = "`b`: the ledger is append-only: this pull request changes or removes an `accepted` entry the base has (PR 6)";
        assert_eq!(problems(&judge(Some(&base), &base, Some(&old), Some(LIMITS), "l.yaml", 7)), [append]);
        let changed = old.replace("then", "now");
        assert_eq!(problems(&judge(Some(&base), &base, Some(&old), Some(&changed), "l.yaml", 7)), [append, pr6]);
    }

    #[test]
    fn removed_and_renamed_benchmarks() {
        let base = ir(&[("a", 100.0), ("old", 100.0)]);
        let head = ir(&[("a", 100.0), ("new", 103.0)]);
        let missing = "`old`: the base has this benchmark and the head doesn't run it: if that's intended, \
                       say so with a `removed` entry (with `renamed_to` for a rename)";
        assert_eq!(gate(&base, &head, LIMITS), [missing]);

        // Removed, `new` is new; renamed, it's compared with `old`.
        assert_eq!(gate(&base, &head, &with("removed", "{pr: 7, bench: old, reason: gone}")), Vec::<String>::new());
        assert_eq!(
            gate(&base, &head, &with("removed", "{pr: 7, bench: old, renamed_to: new, reason: tidier}")),
            [
                "`new` (instructions): grew +3.00% from `old`, beyond the limit (1%), and this pull request doesn't accept it"
            ]
        );

        for (entry, problem) in [
            ("{pr: 7, bench: nope, reason: r}", "`nope`: removed, but the base has no benchmark with this id"),
            ("{pr: 7, bench: a, reason: r}", "`a`: removed, but the head still runs it"),
            (
                "{pr: 7, bench: old, renamed_to: elsewhere, reason: r}",
                "`old`: `renamed_to: elsewhere`, but the head runs no benchmark with that id",
            ),
            (
                "{pr: 7, bench: old, renamed_to: a, reason: r}",
                "`old`: `renamed_to: a`, but the base already had that id: a rename is to a new one",
            ),
            ("{pr: 7, bench: old, renamed_to: '', reason: r}", "`old`: `renamed_to` must be a benchmark id"),
        ] {
            assert!(gate(&base, &head, &with("removed", entry)).contains(&problem.to_string()), "{entry}");
        }

        let (base, head) = (ir(&[("x", 1.0), ("y", 1.0)]), ir(&[("z", 1.0)]));
        let both = format!(
            "{LIMITS}removed:\n  - {{pr: 7, bench: x, renamed_to: z, reason: r}}\n  - {{pr: 7, bench: y, renamed_to: z, reason: r}}\n"
        );
        assert_eq!(gate(&base, &head, &both), ["`y`: `renamed_to: z`, and so is `x`"]);
    }

    #[test]
    fn entries_must_be_needed_and_well_formed() {
        let (base, head) = (ir(&[("a", 100.0)]), ir(&[("a", 100.5), ("n", 1.0)]));
        let accepted = |rest: &str| with("accepted", &format!("{{pr: 7, {rest}}}"));
        for (entry, problem) in [
            (
                "bench: a, metric: instructions, max_percent: 2, reason: r",
                "`a` (instructions): accepted, but it didn't grow beyond the limit (1%): remove the entry, the ledger records only costs that were paid",
            ),
            (
                "bench: n, metric: instructions, max_percent: 2, reason: r",
                "`n` (instructions): accepted, but there's nothing on the base to compare it with",
            ),
            (
                "bench: z, metric: instructions, max_percent: 2, reason: r",
                "`z` (instructions): accepted, but the head doesn't report it",
            ),
            (
                "bench: a, metric: allocs, max_percent: 2, reason: r",
                "`a` (allocs): `allocs` has no limit in the base's ledger, so nothing of it needs accepting",
            ),
            (
                "bench: a, metric: instructions, max_percent: 1, reason: r",
                "`a` (instructions): `max_percent` must be a number above the limit (1%), not 1",
            ),
            (
                "bench: a, metric: instructions, max_percent: 2, reason: ' '",
                "`a` (instructions): `reason` must say why",
            ),
            (
                "bench: a, metric: instructions, reason: r, by: me",
                "`a` (instructions): an `accepted` entry needs `pr`, `bench`, `metric`, `max_percent` and `reason`: missing `max_percent`; unknown `by`",
            ),
        ] {
            assert_eq!(gate(&base, &head, &accepted(entry)), [problem], "{entry}");
        }

        let twice =
            format!("{LIMITS}removed:\n  - {{pr: 7, bench: a, reason: r}}\n  - {{pr: 7, bench: a, reason: again}}\n");
        assert!(gate(&base, &head, &twice).contains(&"`a`: this pull request has two entries for it".to_string()));
    }

    #[test]
    fn until_the_base_names_limits_nothing_is_gated() {
        let (base, head) = (ir(&[("a", 100.0)]), ir(&[("a", 200.0)]));

        // The pull request that adds the limits may rewrite what was there: it's recorded only.
        let old = "accepted:\n  - {pr: 6, bench: a, max_percent: 3, reason: then}\n";
        let new = with("accepted", "{pr: 6, bench: a, metric: instructions, max_percent: 3, reason: then}");
        let g = judge(Some(&base), &head, Some(old), Some(&new), "l.yaml", 7);
        assert_eq!((problems(&g), g.idle.is_some(), g.ungated.len()), (vec![], true, 1));

        // Its ledger still has to be one the collector reads.
        let g = judge(Some(&base), &head, Some(old), Some(old), "l.yaml", 7);
        assert_eq!(problems(&g), ["the ledger doesn't parse: an `accepted` entry without `metric`"]);
        let g = judge(Some(&base), &head, None, Some("limits: {instructions: 1}\nlimit: 2\n"), "l.yaml", 7);
        assert_eq!(problems(&g), ["the ledger doesn't parse: unknown key `limit`"]);
    }

    #[test]
    fn without_the_base_report_this_pull_requests_entries_fail() {
        let head = ir(&[("a", 100.0)]);
        let ledger = with("accepted", "{pr: 7, bench: a, metric: instructions, max_percent: 2, reason: r}");
        let g = judge(None, &head, Some(LIMITS), Some(&ledger), "l.yaml", 7);
        assert_eq!(problems(&g), ["`a` (instructions): the base has no bench report to compare with"]);
    }

    #[test]
    fn metrics_with_limits_and_without() {
        let mut base = ir(&[("a", 100.0)]);
        let mut head = base.clone();
        base.insert(("a".into(), "allocs".into()), 10.0);
        base.insert(("a".into(), "wall_ns@x".into()), 10.0);
        head.insert(("a".into(), "wall_ns@x".into()), 90.0);

        let limits = "limits: {instructions: 1, allocs: 0}\n";
        let g = judge(Some(&base), &head, Some(limits), Some(limits), "l.yaml", 7);
        assert_eq!(
            problems(&g),
            [
                "`allocs`: the ledger limits it, but the head's report has no such metric",
                "`a` (allocs): the head runs it without this metric"
            ]
        );
        assert_eq!(g.ungated, [(("a".into(), "wall_ns@x".into()), Some(10.0), 90.0)]);
    }

    #[test]
    fn summary_and_ledger_lines() {
        let (base, head) = (ir(&[("a", 1000.0)]), ir(&[("a", 1023.4)]));
        let md = markdown(&judge(Some(&base), &head, Some(LIMITS), Some(LIMITS), "l.yaml", 7), "l.yaml", 7);
        assert!(md.contains("**The gate fails**: 1 problem, listed below."), "{md}");
        assert!(md.contains("  - pr: 7\n    bench: \"a\"\n    metric: instructions\n    max_percent: 2.34\n"), "{md}");
        assert!(md.contains("| `a` | `instructions` | 1,000 | 1,023.4 | **+2.34%** :x: |"), "{md}");
        assert_eq!(number(-1234567.0), "-1,234,567");

        let ledger = "# $schema: …\nlimits:\n  instructions: 1\naccepted:\n  - pr: 6\n    bench: \"a\"\n    metric: instructions\n\
                      removed:\n  - pr: 7\n    bench: a # gone\n";
        assert_eq!(
            [line_of(ledger, "accepted", "a"), line_of(ledger, "removed", "a"), line_of(ledger, "removed", "b")],
            [Some(6), Some(10), None]
        );
    }
}
