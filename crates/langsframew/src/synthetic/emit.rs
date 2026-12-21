//! Writing one synthetic source, through the collector's normalisers and writers.

//
use std::path::Path;

//
use super::timeline::Timeline;
use crate::collect::catalog::Features;
use crate::collect::git::Tag;
use crate::collect::locate::keys;
use crate::collect::normalise::{self, normaliser};
use crate::collect::publish::{Meta, manifest_entry, publish_source};
use crate::collect::verdicts;
use crate::collect::{Norm, Version};

//
use serde_json::{Map, Value, json};

/// A conformance source's features and ledger.
pub(super) type Ledger<'a> = (&'a Features, &'a [Map<String, Value>]);

/// A conformance source's evidence: `{fuzz, bench}`, and the fuzz source's versions.
pub(super) type Evidence<'a> = (Value, Option<&'a [Version]>);

pub(super) struct Emitter<'a> {
    pub(super) out: &'a Path,
    pub(super) entries: Vec<Value>,
}

impl Emitter<'_> {
    /// One source: `make(i, commit, date)` writes version `i`'s report. Returns its versions.
    pub(super) fn emit(
        &mut self,
        (id, kind, title, matrix): (&str, &str, &str, Option<&str>),
        (rows, tags): &Timeline,
        ledger: Option<Ledger>,
        (evidence, fuzz): Evidence,
        mut make: impl FnMut(usize, &str, &str) -> Value,
    ) -> std::io::Result<Vec<Version>> {
        let mut versions = Vec::new();

        for (i, (vid, commit, date, cycle)) in rows.iter().enumerate() {
            let rep = make(i, commit, date);
            let mut norm = if kind == "ci" {
                normalise::run(&rep)
            } else {
                normaliser(kind)(&rep).expect("a synthetic report normalises")
            };

            norm.commit = Some(commit.clone());
            norm.locations = locations(kind, &norm, commit);
            versions.push(Version::new(vid.clone(), commit.clone(), date.clone(), cycle.clone(), norm));
        }

        let meta = Meta {
            id: id.into(),
            kind: kind.into(),
            title: title.into(),
            repo: "syn".into(),
            repo_url: "https://example.invalid/syn".into(),
            branch: "main".into(),
            path: Some("report.json".into()),
            matrix: json!(matrix),
            evidence,
        };

        let (mut features, mut ledger) = ledger.map(|(f, l)| (f.clone(), l.to_vec())).unzip();
        if let Some(fs) = features.as_mut() {
            let mut releases: Vec<&Tag> = tags.values().collect();
            releases.sort_by(|a, b| a.date.cmp(&b.date));
            let releases: Vec<String> = releases.into_iter().map(|t| t.version.clone()).collect();
            verdicts::judge(&mut versions, fs, ledger.as_deref_mut(), Some(&releases), fuzz)
                .expect("synthetic verdicts");
        }

        let index = publish_source(self.out, &meta, &mut versions, tags, features.as_ref(), ledger.as_deref())?;
        self.entries.push(manifest_entry(&meta, Ok(index)));

        Ok(versions)
    }
}

/// Where each key's file is, as a report's `sources` would say: benchmarks in a
/// file per suite, fuzz targets in cargo-fuzz's layout, properties in one file,
/// a conformance case in its feature's file; the rest nowhere.
fn locations(kind: &str, norm: &Norm, commit: &str) -> Map<String, Value> {
    let at = |path: String, first: u64, len: u64| {
        let span = [first, first + len - 1];
        let url = format!("https://example.invalid/syn/blob/{commit}/{path}#L{}-L{}", span[0], span[1]);

        json!({"path": path, "span": span, "commit": commit, "pinned": true, "url": url})
    };

    // A key's place in its file: a stable number from its name.
    let line = |k: &str| k.bytes().fold(0u64, |n, b| (n * 31 + b as u64) % 997) % 400 + 1;

    keys(kind, norm)
        .into_iter()
        .filter_map(|k| {
            let loc = match (kind, k.split_once('/')) {
                ("bench", Some((suite, _))) => at(format!("benches/{suite}.rs"), line(&k), 14),
                ("fuzz", Some(("proptest", p))) => at("tests/properties.rs".into(), line(p), 9),
                ("fuzz", None) if k != "proptest" => {
                    let path = format!("fuzz/fuzz_targets/{k}.rs");
                    let url = format!("https://example.invalid/syn/blob/{commit}/{path}");

                    json!({"path": path, "span": null, "commit": commit, "pinned": true, "url": url})
                }
                ("conformance", Some(_)) => {
                    let (feature, case) = k.rsplit_once('/').expect("<feature>/<case>");

                    at(format!("tests/{feature}.lox"), if case == "a" { 1 } else { 12 }, 10)
                }
                _ => return None,
            };

            Some((k, loc))
        })
        .collect()
}
