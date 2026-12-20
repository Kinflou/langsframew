//! The claims report (DATA.md "conformance"): for each subject (a column of
//! the matrix) and feature, what the implementation says (`state`) and how
//! far its evidence got on the feature's ladder (`level`).

use crate::Outcome;
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;

/// What an implementation says about a feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Supported,
    Partial,
    /// Deliberately left out.
    Ignored,
    /// Not done yet.
    Unsupported,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Supported => "supported",
            State::Partial => "partial",
            State::Ignored => "ignored",
            State::Unsupported => "unsupported",
        }
    }
}

/// One feature's claim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claim {
    pub state: State,
    /// A level of the feature's ladder, as the language defines it; `None`
    /// writes no `level`.
    pub level: Option<String>,
    pub proven_by: Vec<String>,
    pub failing: Vec<String>,
    pub note: Option<String>,
    /// An issue or pull request.
    pub tracking: Option<String>,
}

impl Claim {
    pub fn new(state: State) -> Self {
        Claim { state, level: None, proven_by: Vec::new(), failing: Vec::new(), note: None, tracking: None }
    }

    /// A claim from the outcomes of the cases a feature names: `unsupported`
    /// when every case was not implemented, `partial` when some were,
    /// `supported` when none were. `proven_by` lists the cases that ran,
    /// `failing` those of them that didn't pass (a case missing from
    /// `outcomes` didn't). `level` is left to the caller: what each level
    /// means is the language's, such as `passes` when `failing` is empty.
    pub fn tested(cases: &[String], outcomes: &BTreeMap<String, Outcome>) -> Self {
        let mut claim = Claim::new(State::Supported);
        let mut missing = 0;
        for id in cases {
            match outcomes.get(id) {
                Some(Outcome::NotImplemented(_)) => missing += 1,
                Some(Outcome::Pass) => claim.proven_by.push(id.clone()),
                _ => {
                    claim.proven_by.push(id.clone());
                    claim.failing.push(id.clone());
                }
            }
        }
        if missing > 0 {
            claim.state = if missing == cases.len() { State::Unsupported } else { State::Partial };
        }
        claim
    }

    fn to_json(&self) -> Json {
        let mut c = Map::new();
        c.insert("state".into(), json!(self.state.as_str()));
        let optional = [("level", &self.level), ("note", &self.note), ("tracking", &self.tracking)];
        for (k, v) in optional {
            if let Some(v) = v {
                c.insert(k.into(), json!(v));
            }
        }
        c.insert("proven_by".into(), json!(self.proven_by));
        c.insert("failing".into(), json!(self.failing));
        Json::Object(c)
    }
}

/// One column of the matrix: `name`, then `axes` in key order. Neither may
/// contain `/`.
#[derive(Debug, Clone, Default)]
pub struct Subject {
    pub name: String,
    pub axes: BTreeMap<String, String>,
    /// By feature id.
    pub claims: BTreeMap<String, Claim>,
}

/// The claims report for `subjects`. `commit` is the commit measured, which
/// `publish` requires; a report committed to the repository it measures has
/// none, and is read as measuring the commit that changed it. `run` is the CI
/// run's URL.
pub fn report(commit: Option<&str>, run: Option<&str>, toolchain: Option<&str>, subjects: &[Subject]) -> Json {
    let subjects: Vec<Json> = subjects
        .iter()
        .map(|s| {
            let claims: Map<String, Json> = s.claims.iter().map(|(f, c)| (f.clone(), c.to_json())).collect();
            let mut subject = json!({ "name": s.name, "claims": claims });
            if !s.axes.is_empty() {
                subject["axes"] = json!(s.axes);
            }
            subject
        })
        .collect();
    let mut report = json!({ "format": 1, "subjects": subjects });
    for (k, v) in [("commit", commit), ("run", run), ("toolchain", toolchain)] {
        if let Some(v) = v {
            report[k] = json!(v);
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run_all;
    use crate::tests::{Counter, Len};
    use langsframew::collect::normalise::conformance;

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_claim_is_what_its_cases_gave() {
        let mut outcomes = BTreeMap::new();
        outcomes.insert("a/ok".to_string(), Outcome::Pass);
        outcomes.insert("a/bad".to_string(), Outcome::Fail("no".into()));
        outcomes.insert("a/none".to_string(), Outcome::NotImplemented("x".into()));

        let c = Claim::tested(&ids(&["a/ok", "a/bad", "a/unrun"]), &outcomes);
        assert_eq!((c.state, c.proven_by.len()), (State::Supported, 3));
        assert_eq!(c.failing, ids(&["a/bad", "a/unrun"]));
        assert_eq!(Claim::tested(&ids(&["a/ok", "a/none"]), &outcomes).state, State::Partial);
        let none = Claim::tested(&ids(&["a/none"]), &outcomes);
        assert_eq!(none, Claim::new(State::Unsupported));
    }

    /// What `report` writes is what the collector reads.
    #[test]
    fn the_collector_reads_the_report() {
        let cases = [Len("len/abc", 3), Len("len/ab", 3)];
        let outcomes = run_all(&cases.iter().collect::<Vec<_>>(), &mut Counter).unwrap();
        let claim = |names: &[&str]| {
            let mut c = Claim::tested(&ids(names), &outcomes);
            c.level = Some(if c.failing.is_empty() { "passes" } else { "builds" }.into());
            c
        };
        let mut subject = Subject { name: "counter".into(), ..Default::default() };
        subject.axes.insert("target".into(), "wasm32".into());
        subject.claims.insert("len/short".into(), claim(&["len/abc"]));
        subject.claims.insert("len/all".into(), claim(&["len/abc", "len/ab"]));
        subject.claims.insert("len/unicode".into(), Claim::new(State::Ignored));

        let n = conformance(&report(Some("4be1"), Some("https://ci/1"), None, &[subject.clone()])).unwrap();
        assert_eq!((n.commit.as_deref(), n.run.as_deref(), n.toolchain), (Some("4be1"), Some("https://ci/1"), None));
        let row = |k: &str, m: &str| n.rows.get(&(k.to_string(), m.to_string())).map(|r| r.value.clone());
        let col = "counter[target=wasm32]";
        assert_eq!(row(&format!("{col}/len/short"), "level"), Some(json!("passes")));
        assert_eq!(row(&format!("{col}/len/all"), "level"), Some(json!("builds")));
        assert_eq!(row(&format!("{col}/len/unicode"), "state"), Some(json!("ignored")));
        assert_eq!(row(&format!("{col}/len/unicode"), "level"), None);
        assert_eq!(n.shard["subjects"][col]["len/all"]["failing"], json!(["len/ab"]));
        let committed = report(None, None, None, &[subject]);
        assert!(committed.get("commit").is_none());
        assert_eq!(conformance(&committed).unwrap().commit, None);
    }
}
