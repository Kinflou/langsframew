//! The claims report (DATA.md "conformance"): for each subject (a column of
//! the matrix) and feature, what the implementation says (`state`) and how
//! far its evidence got on the feature's ladder (`level`); and where each
//! case's file is (DATA.md "Locations").

//
use std::collections::BTreeMap;

//
use crate::Outcome;

//
use serde_json::{Map, Value as Json, json};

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

    /// Keys of the fuzz source that exercise the feature (DATA.md "Evidence").
    pub fuzzed_by: Vec<String>,

    /// Keys of the bench source that measure it.
    pub benched_by: Vec<String>,

    pub note: Option<String>,

    /// An issue or pull request.
    pub tracking: Option<String>,
}

impl Claim {
    pub fn new(state: State) -> Self {
        Claim {
            state,
            level: None,
            proven_by: Vec::new(),
            failing: Vec::new(),
            fuzzed_by: Vec::new(),
            benched_by: Vec::new(),
            note: None,
            tracking: None,
        }
    }

    /// A claim from the outcomes of the cases a feature names: `unsupported`
    /// when every case was not implemented, `partial` when some were or some
    /// failed, `supported` when every case passed. `proven_by` lists the cases that ran,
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

        if missing == cases.len() && missing > 0 {
            claim.state = State::Unsupported;
        } else if missing > 0 || !claim.failing.is_empty() {
            claim.state = State::Partial;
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

        for (k, v) in [("fuzzed_by", &self.fuzzed_by), ("benched_by", &self.benched_by)] {
            if !v.is_empty() {
                c.insert(k.into(), json!(v));
            }
        }

        Json::Object(c)
    }
}

/// Where a case's file is: `path` from its repository's root, and `span`, the
/// case's `[first, last]` lines (1-based). `repo` names another declared repo
/// than the report's (a language's shared suite), and `commit` the one that ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub path: String,
    pub span: Option<(u64, u64)>,
    pub repo: Option<String>,
    pub commit: Option<String>,
}

impl Location {
    pub fn new(path: impl Into<String>) -> Self {
        Location { path: path.into(), span: None, repo: None, commit: None }
    }

    fn to_json(&self) -> Json {
        let mut l = json!({ "path": self.path });

        if let Some((a, b)) = self.span {
            l["span"] = json!([a, b]);
        }

        for (k, v) in [("repo", &self.repo), ("commit", &self.commit)] {
            if let Some(v) = v {
                l[k] = json!(v);
            }
        }

        l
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
/// run's URL. `against` is the release of the language the cases were
/// checked against (or `unreleased`); none checks every feature. A subject's
/// `against` axis overrides it. `sources` says where each case is, by case id
/// ([`crate::locations`]); none writes no `sources`.
pub fn report(
    commit: Option<&str>,
    run: Option<&str>,
    toolchain: Option<&str>,
    against: Option<&str>,
    subjects: &[Subject],
    sources: &BTreeMap<String, Location>,
) -> Json {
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

    if !sources.is_empty() {
        report["sources"] = sources.iter().map(|(id, l)| (id.clone(), l.to_json())).collect::<Map<_, _>>().into();
    }

    for (k, v) in [("commit", commit), ("run", run), ("toolchain", toolchain), ("against", against)] {
        if let Some(v) = v {
            report[k] = json!(v);
        }
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Counter, Len};
    use crate::{locations, run_all};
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
        assert_eq!((c.state, c.proven_by.len()), (State::Partial, 3));
        assert_eq!(c.failing, ids(&["a/bad", "a/unrun"]));
        assert_eq!(Claim::tested(&ids(&["a/ok", "a/none"]), &outcomes).state, State::Partial);
        assert_eq!(Claim::tested(&ids(&["a/ok"]), &outcomes).state, State::Supported);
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

        let mut fuzzed = claim(&["len/abc"]);
        (fuzzed.fuzzed_by, fuzzed.benched_by) = (ids(&["len_target"]), ids(&["len/1024"]));
        subject.claims.insert("len/fuzzed".into(), fuzzed);

        let none = BTreeMap::new();
        let sources = locations(&cases.iter().collect::<Vec<_>>());
        let rep = report(Some("4be1"), Some("https://ci/1"), None, Some("1.0"), &[subject.clone()], &sources);
        assert_eq!(
            rep["sources"],
            json!({"len/abc": {"path": "cases/len.txt", "span": [3, 3]},
                                          "len/ab": {"path": "cases/len.txt", "span": [2, 2]}})
        );

        let n = conformance(&rep).unwrap();
        assert_eq!((n.commit.as_deref(), n.run.as_deref(), n.toolchain), (Some("4be1"), Some("https://ci/1"), None));

        let row = |k: &str, m: &str| n.rows.get(&(k.to_string(), m.to_string())).map(|r| r.value.clone());
        let col = "counter[target=wasm32]";
        assert_eq!(row(&format!("{col}/len/short"), "level"), Some(json!("passes")));
        assert_eq!(row(&format!("{col}/len/all"), "level"), Some(json!("builds")));
        assert_eq!(row(&format!("{col}/len/unicode"), "state"), Some(json!("ignored")));
        assert_eq!(row(&format!("{col}/len/unicode"), "level"), None);
        assert_eq!(n.shard["subjects"][col]["len/all"]["failing"], json!(["len/ab"]));

        let fz = &n.shard["subjects"][col]["len/fuzzed"];
        assert_eq!((&fz["fuzzed_by"], &fz["benched_by"]), (&json!(["len_target"]), &json!(["len/1024"])));
        assert_eq!(n.shard["subjects"][col]["len/all"]["fuzzed_by"], Json::Null);
        assert_eq!(n.shard["against"], json!({col: "1.0"}));

        let committed = report(None, None, None, None, &[subject], &none);
        assert!(committed.get("sources").is_none() && committed.get("against").is_none());
        assert!(committed.get("commit").is_none());
        assert_eq!(conformance(&committed).unwrap().commit, None);
    }
}
