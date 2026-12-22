//! Steps (DATA.md "Steps"): a bench metric's moves beyond its ledger limit
//! from one version to the next.

//
use std::collections::{BTreeSet, HashMap, HashSet};

//
use super::catalog::{self, Limits};
use super::config::{Source, parse_config};
use super::{Collector, SourceError, Version, prefix, warn};

//
use serde_json::{Map, Value, json};

impl Collector<'_> {
    /// A bench source's steps; None when no version's ledger names `limits`.
    /// Each version's limits are its ledger's at its measured commit.
    pub(super) fn steps_for(
        &mut self,
        src: &Source,
        versions: &[Version],
        ledger: &[Map<String, Value>],
    ) -> Result<Option<Vec<Value>>, SourceError> {
        let Some(path) = &src.ledger else { return Ok(None) };
        let repo = self.repo(&src.repo)?;
        let oids = repo.objects(&versions.iter().map(|v| format!("{}:{path}", v.commit)).collect::<Vec<_>>())?;
        let blobs: Vec<String> = oids.iter().flatten().cloned().collect::<BTreeSet<_>>().into_iter().collect();

        // A ledger that doesn't parse at a commit names no limits there.
        let mut read: HashMap<&str, Option<Limits>> = HashMap::new();
        for (oid, raw) in blobs.iter().zip(repo.blobs(&blobs)?) {
            let parsed = raw
                .ok_or_else(|| "not found".to_string())
                .and_then(|r| String::from_utf8(r).map_err(|e| e.to_string()))
                .and_then(|t| parse_config(path, &t))
                .and_then(|d| catalog::limits(&d));
            let limits = parsed.unwrap_or_else(|e| {
                let at = oids.iter().position(|o| o.as_ref() == Some(oid)).map_or("", |i| &versions[i].commit);
                warn(&format!("{}: ledger {path} at {}: {e}", src.id, prefix(at, 10)));

                None
            });
            read.insert(oid, limits);
        }

        let limits: Vec<Option<Limits>> = oids.iter().map(|o| o.as_deref().and_then(|o| read[o].clone())).collect();
        let reported: HashSet<&str> =
            versions.iter().flat_map(|v| v.norm.rows.keys().map(|(_, m)| m.as_str())).collect();
        let named: BTreeSet<&str> = limits.iter().flatten().flat_map(|l| l.keys().map(String::as_str)).collect();
        for m in named.into_iter().filter(|m| !reported.contains(m)) {
            warn(&format!("{}: the ledger limits {m}, which no report has", src.id));
        }

        Ok(limits.iter().any(Option::is_some).then(|| steps(versions, &limits, ledger)))
    }
}

/// Each move of more than its metric's limit from version i−1 to i, by
/// version i−1's `limits`: those the changes after it were gated by. In
/// version order, then by key. A rise is `accepted` when an `accepted` entry
/// of `ledger` names its bench and metric at version i (`entry` is the
/// entry's index), otherwise `unexplained`; a drop is an `improvement`.
pub(crate) fn steps(versions: &[Version], limits: &[Option<Limits>], ledger: &[Map<String, Value>]) -> Vec<Value> {
    // The `accepted` entries' indexes by `(bench, metric, version)`; the first of two wins.
    let mut accepted: HashMap<(&str, &str, u64), usize> = HashMap::new();
    for (n, e) in ledger.iter().enumerate().filter(|(_, e)| e.get("kind") == Some(&json!("accepted"))) {
        let field = |f: &str| e.get(f).and_then(Value::as_str);
        if let (Some(b), Some(m), Some(v)) = (field("bench"), field("metric"), e.get("version").and_then(Value::as_u64))
        {
            accepted.entry((b, m, v)).or_insert(n);
        }
    }

    let mut out = Vec::new();

    for i in 1..versions.len() {
        let Some(limits) = &limits[i - 1] else { continue };
        let (before, after) = (&versions[i - 1].norm.rows, &versions[i].norm.rows);
        let mut keys: Vec<_> = after.keys().filter(|(_, m)| limits.contains_key(m)).collect();
        keys.sort();

        for k in keys {
            let Some(a) = before.get(k) else { continue };
            let b = &after[k];
            let (Some(from), Some(to)) = (a.value.as_f64(), b.value.as_f64()) else { continue };
            let Some(percent) = change(from, to) else { continue };
            let limit = limits[&k.1];
            if percent.abs() <= limit {
                continue;
            }

            let entry = accepted.get(&(k.0.as_str(), k.1.as_str(), i as u64)).copied().filter(|_| percent > 0.0);
            let status = match (percent > 0.0, entry) {
                (false, _) => "improvement",
                (true, Some(_)) => "accepted",
                (true, None) => "unexplained",
            };

            out.push(json!({"version": i, "bench": k.0, "metric": k.1, "from": a.value, "to": b.value,
                            "percent": percent, "limit": limit, "status": status, "entry": entry}));
        }
    }

    out
}

/// The change from `from` to `to`, in percent of `from`; None from 0. The
/// gate compares a pull request's values the same way.
pub(crate) fn change(from: f64, to: f64) -> Option<f64> {
    (from != 0.0).then(|| (to - from) / from.abs() * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::{Norm, Row, key};

    fn version(rows: &[(&str, &str, Value)]) -> Version {
        let mut norm = Norm::default();
        for (k, m, v) in rows {
            norm.rows.insert(key(*k, *m), Row { value: v.clone(), unit: None, typ: "number" });
        }

        Version::new(String::new(), String::new(), String::new(), String::new(), norm)
    }

    #[test]
    fn steps_by_the_previous_versions_limits() {
        let versions = [
            version(&[
                ("a", "instructions", json!(100)),
                ("a", "wall_ns@x", json!(100)),
                ("z", "instructions", json!(0)),
            ]),
            version(&[
                ("a", "instructions", json!(110)),
                ("a", "wall_ns@x", json!(200)),
                ("z", "instructions", json!(5)),
            ]),
            version(&[("a", "instructions", json!(106)), ("b", "instructions", json!(1))]),
            version(&[("a", "instructions", json!(107.5)), ("b", "instructions", json!(2))]),
            version(&[("a", "instructions", json!(200)), ("b", "instructions", json!(3))]),
            version(&[("a", "instructions", json!(200)), ("b", "instructions", Value::Null)]),
        ];
        let five = Some(Limits::from([("instructions".into(), 5.0)]));
        let one = Some(Limits::from([("instructions".into(), 1.0)]));
        let limits = [five.clone(), five, one.clone(), None, one.clone(), one.clone()];
        let ledger: Vec<Map<String, Value>> = [
            json!({"kind": "removed", "bench": "a", "metric": null, "version": 1}),
            json!({"kind": "accepted", "bench": "a", "metric": "wall_ns@x", "version": 1}),
            json!({"kind": "accepted", "bench": "a", "metric": "instructions", "version": 1}),
        ]
        .map(|e| e.as_object().unwrap().clone())
        .into();

        let all = steps(&versions, &limits, &ledger);
        let got: Vec<(Value, &str, &str)> = all
            .iter()
            .map(|s| (s["version"].clone(), s["bench"].as_str().unwrap(), s["status"].as_str().unwrap()))
            .collect();

        // 1: a +10%, accepted by the third entry; wall time has no limit; a move from 0 is no step.
        // 2: a −3.6% is within version 1's 5%. 3: by version 2's 1%, a +1.4% and b +100%.
        // 4: version 3 names no limits. 5: a is level, and b null.
        assert_eq!(got, [(json!(1), "a", "accepted"), (json!(3), "a", "unexplained"), (json!(3), "b", "unexplained")]);
        assert_eq!(
            (&all[0]["entry"], &all[0]["limit"], &all[0]["from"], &all[0]["to"]),
            (&json!(2), &json!(5.0), &json!(100), &json!(110))
        );

        let drop = [version(&[("a", "instructions", json!(100))]), version(&[("a", "instructions", json!(50))])];
        let s = steps(&drop, &[one, None], &ledger);
        assert_eq!(
            (&s[0]["status"], &s[0]["entry"], &s[0]["percent"]),
            (&json!("improvement"), &Value::Null, &json!(-50.0))
        );
    }
}
