//! Conformance verdicts (DATA.md "Verdicts"): renames, which features apply,
//! levels lowered to what their evidence shows, each claim's verdict, and
//! parents' verdicts from their parts.

//
use std::collections::{BTreeSet, HashMap, HashSet};

//
use super::catalog::{Catalog, Feature, Features, Roles};
use super::{Key, Row, UNRELEASED, Version, key, prefix};
use crate::Result;

//
use chrono::DateTime;
use serde_json::{Map, Value, json};

pub const VERDICTS: [&str; 6] = ["proven", "unproven", "regressed", "partial", "ignored", "unsupported"];
/// The verdict of a feature that doesn't apply to a subject: newer than the version it was checked
/// against, or outside its role.
pub const NA: &str = "n/a";
/// The flag of a claim on a feature outside its subject's role.
const OUT_OF_ROLE: &str = "out-of-role";

/// A conformance source's verdicts, in its `versions` (in order): `rename`,
/// then `applies` and `within_roles` when there are `releases` (without a
/// catalog there is no `since` and no role, so every feature applies),
/// `check_levels` against `fuzz`, `add_verdicts` and `roll_up`. `catalog`'s
/// features gain the retired ids, and `ledger` the renames.
pub(crate) fn judge(
    versions: &mut [Version],
    catalog: &mut Catalog,
    mut ledger: Option<&mut [Map<String, Value>]>,
    fuzz: Option<&[Version]>,
) -> Result<()> {
    let Catalog { features, roles, releases } = catalog;
    rename(versions, features, ledger.as_deref_mut())?;
    if let Some(releases) = releases {
        applies(versions, features, releases)?;
        within_roles(versions, features, roles)?;
    }

    let ledger = ledger.as_deref();
    check_levels(versions, features, fuzz);
    add_verdicts(versions, features, ledger);
    roll_up(versions, features, ledger);

    Ok(())
}

/// Seconds from `a` to `b` (ISO 8601 dates), or None when one doesn't parse.
fn seconds(a: &str, b: &str) -> Option<i64> {
    let at = |d: &str| DateTime::parse_from_rfc3339(d).ok();

    Some((at(b)? - at(a)?).num_seconds())
}

/// Why a `by: fuzz` level's check fails (DATA.md "Evidence"); empty when it
/// passes. `fuzz` is the evidence source's version the check reads: `None`
/// without a source, `Some(None)` when it has no version yet; `within` the
/// level's greatest age, in days before `date`, the claim's version's.
fn fuzz_check(fuzz: Option<Option<&Version>>, within: Option<u64>, date: &str, named: &Value) -> Vec<Value> {
    let why = |key: Option<&str>, reason: &str| json!({"key": key, "reason": reason});
    let Some(fuzz) = fuzz else { return vec![why(None, "no source")] };
    let Some(fv) = fuzz else { return vec![why(None, "no version")] };
    if within.is_some_and(|w| seconds(&fv.date, date).is_none_or(|s| s > w as i64 * 86_400)) {
        return vec![why(None, "stale")];
    }

    let named: Vec<&str> = named.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if named.is_empty() {
        return vec![why(None, "none named")];
    }

    let reason = |k: &str| {
        let get = |m: &str| fv.norm.rows.get(&key(k, m)).map(|r| &r.value).filter(|v| !v.is_null());
        if k.starts_with("proptest/") {
            return get("verdict").map_or(Some("missing"), |v| (v != "pass").then_some("failing"));
        }
        match (get("executions").and_then(Value::as_f64), get("findings").and_then(Value::as_f64)) {
            (None, _) | (_, None) => Some("missing"),
            (Some(e), _) if e <= 0.0 => Some("not run"),
            (_, Some(f)) if f > 0.0 => Some("findings"),
            _ => None,
        }
    };

    named.iter().filter_map(|k| reason(k).map(|r| why(Some(k), r))).collect()
}

/// Lower each `level` row to the claim's checked level (DATA.md "Evidence"),
/// and fill the shard's `level`, `lowered` and `evidence`. `fuzz` is the
/// versions of the `evidence.fuzz` source, `None` without one or when it's
/// unpublished.
fn check_levels(versions: &mut [Version], features: &Features, fuzz: Option<&[Version]>) {
    let none = Feature::default();

    for v in versions.iter_mut() {
        // The fuzz source's newest version on or before this one.
        let fv = fuzz.map(|f| f.iter().rev().find(|x| x.date <= v.date));
        v.norm.shard["evidence"] = json!({"fuzz": fv.flatten().map(|x| &x.id)});
        let claims: Vec<String> = v.norm.rows.keys().filter(|(_, m)| m == "level").map(|(k, _)| k.clone()).collect();
        for k in claims {
            let (subject, feat) = k.split_once('/').expect("a claim's key is <subject>/<feature>");
            let f = features.get(feat).unwrap_or(&none);
            let levels = f.levels.as_deref().unwrap_or_default();
            let reported = v.norm.rows[&key(&k, "level")].value.clone();
            let claim = &mut v.norm.shard["subjects"][subject][feat];
            let (level, lowered) = match (reported.as_str(), levels.is_empty()) {
                (None, _) | (Some(_), true) => (reported, Value::Null),
                (Some(l), false) => match levels.iter().position(|x| *x == l) {
                    None => (Value::Null, Value::Null), // a level off the feature's ladder counts as none
                    Some(at) => {
                        let failed = levels[..=at].iter().enumerate().find_map(|(i, lv)| {
                            let why = match f.checks.as_ref().and_then(|cs| cs.get(lv)) {
                                Some(check) => fuzz_check(fv, check.within, &v.date, &claim["fuzzed_by"]),
                                None => Vec::new(),
                            };

                            (!why.is_empty()).then_some((i, why))
                        });
                        match failed {
                            None => (reported.clone(), Value::Null),
                            Some((i, why)) => (
                                i.checked_sub(1).map_or(Value::Null, |j| json!(levels[j])),
                                json!({"from": l, "level": levels[i], "why": why}),
                            ),
                        }
                    }
                },
            };
            (claim["level"], claim["lowered"]) = (level.clone(), lowered);
            v.norm.rows.insert(key(&k, "level"), Row { value: level, unit: None, typ: "state" });
        }
    }
}

/// Claims under a feature's former ids read as it (DATA.md "Renames"): an
/// id in one feature's `replaces` is renamed to it, in each version's rows
/// and shard and in `acknowledged` ledger entries; an id in several (a split)
/// isn't. Every other claimed id not in the catalog joins it as retired. A
/// subject claiming two of a feature's ids in one version is an error.
fn rename(versions: &mut [Version], features: &mut Features, ledger: Option<&mut [Map<String, Value>]>) -> Result<()> {
    let mut holders: HashMap<&str, Vec<&str>> = HashMap::new();

    for (fid, f) in features.iter() {
        for old in f.replaces.iter().flatten() {
            holders.entry(old).or_default().push(fid);
        }
    }

    let to: HashMap<String, String> =
        holders.into_iter().filter(|(_, h)| h.len() == 1).map(|(old, h)| (old.into(), h[0].into())).collect();
    let mut claimed = BTreeSet::new();

    for v in versions.iter_mut() {
        // The id each claim reads as, and the one it was made under.
        let mut seen: HashMap<String, &str> = HashMap::new();
        for (k, _) in v.norm.rows.keys().filter(|(_, m)| m == "state") {
            let (subject, feat) = k.split_once('/').expect("a claim's key is <subject>/<feature>");
            let now = to.get(feat).map_or(feat, String::as_str);
            if let Some(other) = seen.insert(format!("{subject}/{now}"), feat) {
                let at = prefix(&v.id, 10);
                return Err(format!("version {at}: {subject} claims both {other} and {feat}, which are {now}"));
            }
            claimed.insert(now.to_string());
        }

        let moved: Vec<Key> = v
            .norm
            .rows
            .keys()
            .filter(|(k, _)| k.split_once('/').is_some_and(|(_, f)| to.contains_key(f)))
            .cloned()
            .collect();
        for (k, m) in moved {
            let (subject, feat) = k.split_once('/').expect("a claim's key");
            let row = v.norm.rows.swap_remove(&(k.clone(), m.clone())).expect("a row");
            v.norm.rows.insert((format!("{subject}/{}", to[feat]), m), row);
            if let Some(claims) = v.norm.shard["subjects"].get_mut(subject).and_then(Value::as_object_mut)
                && let Some(c) = claims.remove(feat)
            {
                claims.insert(to[feat].clone(), c);
            }
        }
    }

    for e in ledger.into_iter().flatten() {
        if let Some(now) = e.get("feature").and_then(Value::as_str).and_then(|f| to.get(f)) {
            e.insert("feature".into(), json!(now));
        }
    }

    for id in claimed {
        if !features.contains_key(&id) {
            features.insert(id.clone(), Feature { title: json!(id), retired: true, ..Feature::default() });
        }
    }

    Ok(())
}

/// Which features apply to each subject (DATA.md "Catalog versions"): one
/// whose `since` is later than the version the subject was checked against
/// (the shard's `against`) is `n/a` when the subject doesn't claim it, a
/// `verdict` row with no `state`, and flagged `premature` when it does.
/// `releases` are the project's, oldest first; `unreleased` is newer than
/// all of them. An `against` naming neither is an error.
fn applies(versions: &mut [Version], features: &Features, releases: &[String]) -> Result<()> {
    let rank = |v: &str| if v == UNRELEASED { Some(releases.len()) } else { releases.iter().position(|r| r == v) };
    let since: Vec<(&String, &str, usize)> = features
        .iter()
        .filter_map(|(fid, f)| f.since.as_deref().map(|s| (fid, s, rank(s).expect("`since` is checked"))))
        .collect();

    for v in versions.iter_mut() {
        let checked = std::mem::take(&mut v.norm.shard["against"]);
        for (subject, against) in checked.as_object().into_iter().flatten() {
            let against = against.as_str().expect("a version");
            let Some(at) = rank(against) else {
                let at = prefix(&v.id, 10);
                return Err(format!(
                    "version {at}: {subject} is checked against {against}, not a release of the project nor `{UNRELEASED}`"
                ));
            };
            for &(fid, s, _) in since.iter().filter(|(_, _, from)| *from > at) {
                let k = format!("{subject}/{fid}");
                match v.norm.shard["subjects"][subject].get_mut(fid.as_str()) {
                    Some(c) => c["flags"]["premature"] = json!([s]),
                    None => v.norm.row(key(&k, "verdict"), json!(NA), None, "state"),
                }
            }
        }

        v.norm.shard["against"] = checked;
    }

    Ok(())
}

/// Which features each subject answers for (DATA.md "Roles"): one outside the
/// role it names (the shard's `roles`, there renamed to the catalog's ids) is
/// `n/a` when the subject doesn't claim it, and flagged `out-of-role` when it
/// does. Retired features are outside every catalog, so no role decides them.
/// A role the catalog doesn't have is an error.
fn within_roles(versions: &mut [Version], features: &Features, roles: &Roles) -> Result<()> {
    let former: HashMap<&str, &str> =
        roles.iter().flat_map(|(id, r)| r.replaces.iter().flatten().map(move |old| (&**old, &**id))).collect();

    for v in versions.iter_mut() {
        let mut named = std::mem::take(&mut v.norm.shard["roles"]);
        for (subject, name) in named.as_object_mut().into_iter().flatten() {
            let given = name.as_str().expect("a role's id");
            let id = former.get(given).copied().unwrap_or(given);
            let Some(role) = roles.get(id) else {
                return Err(format!("version {}: {subject}'s role {id} isn't in the catalog", prefix(&v.id, 10)));
            };
            for fid in
                features.iter().filter(|(fid, f)| !f.retired && !role.features.contains(*fid)).map(|(fid, _)| fid)
            {
                let k = format!("{subject}/{fid}");
                match v.norm.shard["subjects"][subject].get_mut(fid.as_str()) {
                    Some(c) => c["flags"][OUT_OF_ROLE] = json!([id]),
                    // One that's newer than `against` is `n/a` already, whatever the role.
                    None if v.norm.rows.contains_key(&key(&k, "verdict")) => {}
                    None => {
                        v.norm.row(key(&k, "verdict"), json!(NA), None, "state");
                        v.norm.outside.insert(k);
                    }
                }
            }
            *name = json!(id);
        }

        v.norm.shard["roles"] = named;
    }

    Ok(())
}

/// The `acknowledged` ledger entries, as `(<subject>/<feature>, version)`.
fn acknowledged(ledger: Option<&[Map<String, Value>]>) -> HashSet<(String, usize)> {
    let mut acks = HashSet::new();

    for e in ledger.unwrap_or(&[]) {
        let get = |k: &str| e.get(k).cloned().unwrap_or(Value::Null);
        if let (Some(s), Some(f), Some(v)) = (get("subject").as_str(), get("feature").as_str(), get("version").as_u64())
        {
            acks.insert((format!("{s}/{f}"), v as usize));
        }
    }

    acks
}

/// A `verdict` row beside every `state` row (DATA.md "Verdicts"). `versions`
/// are in order, since a verdict depends on the ones before it. An
/// acknowledged entry in `ledger` forgets that its claim was proven. A
/// `supported` claim with `failing` tests is `unproven` and flagged
/// `contradicted`; a `proven` one whose `proven_by` lost ids since the
/// version before is flagged `weakened`, unless acknowledged there. Each flag
/// is a row, and the shard's `flags` names its ids. A feature's `required`
/// tests (`catalog::expand_tests`) must all be in `proven_by` or `failing`
/// for a `supported` claim to be `proven`; the shard's `absent` lists the
/// rest, and such a feature is never `weakened`. A feature proven while its
/// subject answered for it, and `n/a` now because the subject took another
/// role, is `regressed` until acknowledged: a role can't hide a drop.
fn add_verdicts(versions: &mut [Version], features: &Features, ledger: Option<&[Map<String, Value>]>) {
    let acks = acknowledged(ledger);
    let mut proven: HashSet<String> = HashSet::new();

    // Those proven while inside their subject's role.
    let mut owed: HashSet<String> = HashSet::new();

    // Each claim's `proven_by` at the last version that had it.
    let mut before: HashMap<String, Vec<Value>> = HashMap::new();
    let none = Feature::default();

    for (vi, v) in versions.iter_mut().enumerate() {
        let (rows, shard) = (&mut v.norm.rows, &mut v.norm.shard);
        let claims: Vec<String> = rows.keys().filter(|(_, m)| m == "state").map(|(k, _)| k.clone()).collect();
        for k in claims {
            if acks.contains(&(k.clone(), vi)) {
                proven.remove(&k);
                owed.remove(&k);
            }
            let (subject, feat) = k.split_once('/').unwrap_or(("", ""));
            let claim = shard.get_mut("subjects").and_then(|s| s.get_mut(subject)).and_then(|s| s.get_mut(feat));
            let f = features.get(feat).unwrap_or(&none);
            let levels = f.levels.as_deref().unwrap_or_default();
            let at = |l: &str| levels.iter().position(|x| *x == l);
            let level = rows.get(&key(&k, "level")).and_then(|r| r.value.as_str()).map(str::to_string);
            let state = rows[&key(&k, "state")].value.as_str().map(str::to_string);
            let mut verdict = match (state.as_deref(), f.requires.as_deref()) {
                (Some("supported"), Some(req)) if level.as_deref().and_then(at) >= at(req) => Some("proven".into()),
                (Some("supported"), Some(_)) => Some("unproven".into()),
                (Some("supported"), None) => Some("proven".into()),
                (s, _) => s.map(str::to_string),
            };
            if let Some(c) = claim {
                let ids = |f: &str| c[f].as_array().cloned().unwrap_or_default();

                // Flags set before verdicts (`premature`), then this one's.
                let mut flags = c["flags"].as_object().cloned().unwrap_or_default();
                if state.as_deref() == Some("supported") && !ids("failing").is_empty() {
                    verdict = Some("unproven".into());
                    flags.insert("contradicted".into(), json!(ids("failing")));
                }
                let now = ids("proven_by");
                let kept: HashSet<&str> = now.iter().filter_map(Value::as_str).collect();

                // The catalog's tests decide: every one ran, and none failed (`contradicted` above).
                if let Some(required) = &f.required {
                    let failing = ids("failing");
                    let ran = |t: &str| kept.contains(t) || failing.iter().any(|x| x.as_str() == Some(t));
                    let absent: Vec<&String> = required.iter().filter(|t| !ran(t)).collect();
                    if state.as_deref() == Some("supported") && !absent.is_empty() {
                        verdict = Some("unproven".into());
                    }
                    c["absent"] = json!(absent);
                }
                let was = before.insert(k.clone(), now.clone()).unwrap_or_default();
                let lost: Vec<&Value> = was.iter().filter(|x| !x.as_str().is_some_and(|x| kept.contains(x))).collect();
                let weakened = verdict.as_deref() == Some("proven") && f.required.is_none() && !lost.is_empty();
                if weakened && !acks.contains(&(k.clone(), vi)) {
                    flags.insert("weakened".into(), json!(lost));
                }
                for flag in flags.keys() {
                    rows.insert(key(&k, flag), Row { value: json!(true), unit: None, typ: "state" });
                }
                c["flags"] = if flags.is_empty() { Value::Null } else { Value::Object(flags) };
            }
            if verdict.as_deref() == Some("proven") {
                proven.insert(k.clone());
                if !rows.contains_key(&key(&k, OUT_OF_ROLE)) {
                    owed.insert(k.clone());
                }
            } else if verdict.is_some() && proven.contains(&k) {
                verdict = Some("regressed".into());
            }
            rows.insert(key(&k, "verdict"), Row { value: json!(verdict), unit: None, typ: "state" });
        }

        for k in &v.norm.outside {
            if acks.contains(&(k.clone(), vi)) {
                proven.remove(k);
                owed.remove(k);
            }
            if owed.contains(k) {
                rows.insert(key(k, "verdict"), Row { value: json!("regressed"), unit: None, typ: "state" });
            }
        }
    }
}

/// Each parent's verdict from its parts (DATA.md "Composition"), after
/// `add_verdicts`. A part counts when it's required and applies to the version
/// and the subject's role (not `n/a`, nor `premature` or `out-of-role`, nor
/// `regressed` by leaving the role); a parent with counted parts, one of them
/// claimed, is `proven` when they all are, `partial` when some are and
/// `unproven` when none is, and the shard's `parts` names which. A parent the
/// subject claims keeps its own verdict, flagged `contradicted` when the parts
/// disagree on `proven`. A parent that was `proven`, either way, and isn't now
/// is `regressed`, unless acknowledged; so is one that left the role, as in
/// `add_verdicts`.
fn roll_up(versions: &mut [Version], features: &Features, ledger: Option<&[Map<String, Value>]>) {
    let mut parts: HashMap<&str, Vec<&str>> = HashMap::new();

    for (fid, f) in features {
        if let Some(p) = &f.parent {
            let required = parts.entry(p).or_default();
            if !f.optional {
                required.push(fid);
            }
        }
    }

    // A part's id extends its parent's, so the deepest parents come first and
    // a part that is a parent is decided before its own parent.
    let mut parents: Vec<&str> = parts.keys().copied().collect();
    parents.sort_by_key(|p| (std::cmp::Reverse(p.matches('/').count()), *p));
    let acks = acknowledged(ledger);
    let (mut proven, mut owed): (HashSet<String>, HashSet<String>) = Default::default();

    for (vi, v) in versions.iter_mut().enumerate() {
        let (rows, shard, outside) = (&mut v.norm.rows, &mut v.norm.shard, &v.norm.outside);
        let subjects: Vec<String> =
            shard["subjects"].as_object().into_iter().flatten().map(|(s, _)| s.clone()).collect();
        for subject in &subjects {
            for &p in &parents {
                let k = format!("{subject}/{p}");
                if acks.contains(&(k.clone(), vi)) {
                    proven.remove(&k);
                    owed.remove(&k);
                }
                let verdict_of = |id: &str| {
                    rows.get(&key(format!("{subject}/{id}"), "verdict"))
                        .and_then(|r| r.value.as_str())
                        .map(str::to_string)
                };
                let mut verdict = verdict_of(p);
                if verdict.as_deref() == Some(NA) {
                    if outside.contains(&k) && owed.contains(&k) {
                        rows.insert(key(&k, "verdict"), Row { value: json!("regressed"), unit: None, typ: "state" });
                    }
                    continue;
                }
                let excluded = |id: &str| {
                    let flags = &shard["subjects"][subject][id]["flags"];

                    !flags["premature"].is_null()
                        || !flags[OUT_OF_ROLE].is_null()
                        || outside.contains(&format!("{subject}/{id}"))
                };
                let counted: Vec<(&str, Option<String>)> = parts[p]
                    .iter()
                    .map(|c| (*c, verdict_of(c)))
                    .filter(|(c, vd)| vd.as_deref() != Some(NA) && !excluded(c))
                    .collect();
                if counted.iter().any(|(_, vd)| vd.is_some()) {
                    let (yes, no): (Vec<_>, Vec<_>) =
                        counted.iter().partition(|(_, vd)| vd.as_deref() == Some("proven"));
                    let ids = |xs: &[&(&str, Option<String>)]| -> Vec<String> {
                        xs.iter().map(|(c, _)| c.to_string()).collect()
                    };
                    let (yes, no) = (ids(&yes), ids(&no));
                    let rolled = match (yes.is_empty(), no.is_empty()) {
                        (_, true) => "proven",
                        (false, false) => "partial",
                        (true, false) => "unproven",
                    };
                    shard["parts"][subject][p] = json!({"proven": yes, "missing": no});
                    match shard["subjects"][subject].get_mut(p) {
                        None => verdict = Some(rolled.into()),
                        Some(claim) if (verdict.as_deref() == Some("proven")) != (rolled == "proven") => {
                            // The parts that disagree; a claim its failing tests contradict keeps those.
                            let disagree = if rolled == "proven" { yes } else { no };
                            match claim["flags"].as_object_mut() {
                                Some(f) => {
                                    f.entry("contradicted").or_insert(json!(disagree));
                                }
                                None => claim["flags"] = json!({"contradicted": disagree}),
                            }
                            rows.insert(key(&k, "contradicted"), Row { value: json!(true), unit: None, typ: "state" });
                        }
                        Some(_) => {}
                    }
                }
                let Some(vd) = verdict else { continue };
                let vd = if vd == "proven" {
                    proven.insert(k.clone());
                    if !rows.contains_key(&key(&k, OUT_OF_ROLE)) {
                        owed.insert(k.clone());
                    }

                    vd
                } else if proven.contains(&k) {
                    "regressed".into()
                } else {
                    vd
                };
                rows.insert(key(&k, "verdict"), Row { value: json!(vd), unit: None, typ: "state" });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::Norm;
    use crate::collect::catalog::{catalog_map, expand_tests, role_map};
    use crate::collect::normalise::{conformance, fuzz};

    /// A conformance version at `date` with one claim per `(feature, claim)`.
    fn claims_at(date: &str, claims: Value) -> Version {
        let n = conformance(&json!({"subjects": [{"name": "r", "claims": claims}]})).unwrap();
        Version::new(date.into(), date.into(), date.into(), "unreleased".into(), n)
    }

    #[test]
    fn checked_levels() {
        let fuzz_rep = json!({"targets": {"ok": {"executions": 9, "findings": 0}, "idle": {"executions": 0, "findings": 0},
                                          "crash": {"executions": 9, "findings": 2}, "broken": {"error": "x"}},
                              "proptest": {"cases": 1, "properties": {"p": "pass", "q": "fail"}}});
        let day = |d: u32| format!("2026-01-{d:02}T09:00:00Z");
        let fv = Version::new("f1".into(), "c".into(), day(2), "unreleased".into(), fuzz(&fuzz_rep).unwrap());
        // `h` takes fuzzing no older than a day
        let ladder = |id: &str, fuzzed: Value| json!({"id": id, "levels": ["builds", fuzzed, "beyond"]});
        let features = catalog_map(&json!({
            "ladder": [ladder("l", json!({"id": "fuzzed", "by": "fuzz"})),
                       ladder("day", json!({"id": "fuzzed", "by": "fuzz", "within": 1}))],
            "feature": [{"id": "f", "ladder": "l"}, {"id": "g", "ladder": "l"}, {"id": "h", "ladder": "day"}]}))
        .unwrap();
        let at = |l: &str, by: Value| json!({"state": "supported", "level": l, "fuzzed_by": by});
        let mut vs = [
            claims_at(&day(1), json!({"f": at("fuzzed", json!(["ok"]))})),
            claims_at(
                &day(3),
                json!({
                "f": at("beyond", json!(["ok", "proptest/p"])),
                "g": at("fuzzed", json!(["idle", "crash", "broken", "nope", "proptest/q", "proptest/r"])),
                "h": at("fuzzed", json!(["ok"]))}),
            ),
            claims_at(
                &day(4),
                json!({"f": at("builds", Value::Null), "g": at("fuzzed", Value::Null),
                                      "h": at("fuzzed", json!(["ok"]))}),
            ),
        ];
        check_levels(&mut vs, &features, Some(std::slice::from_ref(&fv)));
        let claim = |v: &Version, f: &str| v.norm.shard["subjects"]["r"][f].clone();
        let why = |c: Value| c["lowered"]["why"].clone();
        // Before the fuzz source's first version there's nothing to read.
        assert_eq!(vs[0].norm.shard["evidence"], json!({"fuzz": null}));
        assert_eq!(claim(&vs[0], "f")["level"], "builds");
        assert_eq!(why(claim(&vs[0], "f")), json!([{"key": null, "reason": "no version"}]));
        // A level above a checked one passes through it.
        assert_eq!(vs[1].norm.shard["evidence"], json!({"fuzz": "f1"}));
        assert_eq!((&claim(&vs[1], "f")["level"], &claim(&vs[1], "f")["lowered"]), (&json!("beyond"), &Value::Null));
        assert_eq!(claim(&vs[1], "g")["lowered"]["from"], "fuzzed");
        assert_eq!(claim(&vs[1], "g")["reported_level"], "fuzzed");
        assert_eq!(vs[1].norm.rows[&key("r/g", "level")].value, "builds");
        let reasons: Vec<(Value, Value)> = why(claim(&vs[1], "g"))
            .as_array()
            .unwrap()
            .iter()
            .map(|w| (w["key"].clone(), w["reason"].clone()))
            .collect();
        assert_eq!(
            reasons,
            [
                ("broken", "missing"),
                ("crash", "findings"),
                ("idle", "not run"),
                ("nope", "missing"),
                ("proptest/q", "failing"),
                ("proptest/r", "missing")
            ]
            .map(|(k, r)| (json!(k), json!(r)))
        );
        // An unchecked level stands; a checked one needs its targets named.
        assert_eq!(claim(&vs[2], "f")["lowered"], Value::Null);
        assert_eq!(why(claim(&vs[2], "g")), json!([{"key": null, "reason": "none named"}]));
        // A day old is fresh enough for `h`; two days isn't.
        assert_eq!(claim(&vs[1], "h")["lowered"], Value::Null);
        assert_eq!(why(claim(&vs[2], "h")), json!([{"key": null, "reason": "stale"}]));
        // Without a fuzz source, every check fails.
        check_levels(&mut vs[1..2], &features, None);
        assert_eq!(why(claim(&vs[1], "f")), json!([{"key": null, "reason": "no source"}]));
        assert_eq!(claim(&vs[1], "f")["level"], "builds");
    }

    #[test]
    fn renames_and_retired() {
        let mut features = catalog_map(&json!({"feature": [
            {"id": "new", "replaces": ["old"]}, {"id": "a", "replaces": ["split"]}, {"id": "b", "replaces": ["split"]},
            {"id": "keep"}]}))
        .unwrap();
        let at = |id: &str, claims: Value| {
            let n = conformance(&json!({"subjects": [{"name": "r", "claims": claims}]})).unwrap();
            Version::new(id.into(), id.into(), id.into(), "unreleased".into(), n)
        };
        let sup = json!({"state": "supported"});
        let mut vs = [
            at("v1", json!({"old": sup, "split": sup, "gone": sup})),
            at("v2", json!({"new": {"state": "partial"}, "keep": sup})),
        ];
        let ack = json!({"kind": "acknowledged", "subject": "r", "feature": "old", "pr": 1, "commit": null,
                         "reason": null, "version": null});
        let mut ledger = vec![ack.as_object().unwrap().clone()];
        rename(&mut vs, &mut features, Some(&mut ledger)).unwrap();
        assert!(
            vs[0].norm.rows.contains_key(&key("r/new", "state"))
                && !vs[0].norm.rows.contains_key(&key("r/old", "state"))
        );
        assert_eq!(vs[0].norm.shard["subjects"]["r"]["new"]["state"], "supported");
        assert!(vs[0].norm.shard["subjects"]["r"].get("old").is_none());
        assert_eq!(ledger[0]["feature"], "new");
        let retired: Vec<&str> = features.iter().filter(|(_, f)| f.retired).map(|(id, _)| id.as_str()).collect();
        assert_eq!(retired, ["gone", "split"]);
        assert!(!features["new"].retired);
        // The history carries over the rename: proven under `old`, partial under `new`.
        add_verdicts(&mut vs, &features, None);
        assert_eq!(vs[1].norm.rows[&key("r/new", "verdict")].value, "regressed");

        let mut clash = [at("v3", json!({"old": sup, "new": sup}))];
        let err = rename(&mut clash, &mut features, None).unwrap_err();
        assert!(err.contains("r claims both new and old, which are new"), "{err}");
    }

    #[test]
    fn against_and_na() {
        let features = catalog_map(&json!({"feature": [
            {"id": "old"}, {"id": "mid", "since": "1.0"}, {"id": "new", "since": "unreleased"}]}))
        .unwrap();
        let releases = ["0.9".to_string(), "1.0".to_string()];
        let at = |id: &str, rep: Value| {
            Version::new(id.into(), id.into(), id.into(), "unreleased".into(), conformance(&rep).unwrap())
        };
        let sup = json!({"state": "supported"});
        let mut vs = [
            // `r` against 0.9 claims `new` (premature) but not `mid` (n/a); `s`'s axis overrides.
            at(
                "v1",
                json!({"against": "0.9", "subjects": [{"name": "r", "claims": {"old": sup, "new": sup}},
                                                            {"name": "s", "axes": {"against": "1.0"}, "claims": {"mid": sup}}]}),
            ),
            // `r` moves back to 0.9 after proving `mid` against 1.0: `n/a`, not `regressed`.
            at("v2", json!({"against": "1.0", "subjects": [{"name": "r", "claims": {"mid": sup}}]})),
            at("v3", json!({"against": "0.9", "subjects": [{"name": "r", "claims": {}}]})),
            at("v4", json!({"subjects": [{"name": "r", "claims": {"mid": {"state": "partial"}}}]})),
        ];
        assert_eq!(vs[0].norm.shard["against"], json!({"r": "0.9", "s[against=1.0]": "1.0"}));
        applies(&mut vs, &features, &releases).unwrap();
        add_verdicts(&mut vs, &features, None);
        let verdict = |v: &Version, k: &str| v.norm.rows.get(&key(k, "verdict")).map(|r| r.value.clone());
        assert_eq!(verdict(&vs[0], "r/mid"), Some(json!(NA)));
        assert_eq!(verdict(&vs[0], "r/new"), Some(json!("proven")));
        assert_eq!(vs[0].norm.rows[&key("r/new", "premature")].value, true);
        assert_eq!(vs[0].norm.shard["subjects"]["r"]["new"]["flags"], json!({"premature": ["unreleased"]}));
        assert_eq!(verdict(&vs[0], "s[against=1.0]/new"), Some(json!(NA)));
        assert_eq!(verdict(&vs[0], "s[against=1.0]/mid"), Some(json!("proven")));
        assert_eq!(verdict(&vs[2], "r/mid"), Some(json!(NA)));
        // Without `against` every feature applies: the drop from `proven` is a regression.
        assert_eq!(verdict(&vs[3], "r/mid"), Some(json!("regressed")));
        assert_eq!(verdict(&vs[3], "r/new"), None);

        let mut bad = [at("v5", json!({"against": "2.0", "subjects": [{"name": "r"}]}))];
        assert!(applies(&mut bad, &features, &releases).unwrap_err().contains("r is checked against 2.0"));
        for rep in
            [json!({"against": 1, "subjects": []}), json!({"subjects": [{"name": "r", "axes": {"against": ""}}]})]
        {
            assert!(conformance(&rep).is_err(), "{rep}");
        }
    }

    #[test]
    fn roll_ups() {
        let features = catalog_map(&json!({"feature": [
            {"id": "c"}, {"id": "c/a", "parent": "c"}, {"id": "c/b", "parent": "c"},
            {"id": "c/b/x", "parent": "c/b"}, {"id": "c/b/y", "parent": "c/b", "optional": true},
            {"id": "c/n", "parent": "c", "since": "unreleased"},
            {"id": "d"}, {"id": "d/o", "parent": "d", "optional": true}, {"id": "e"}]}))
        .unwrap();
        let sup = json!({"state": "supported"});
        let at = |id: &str, claims: Value| {
            let rep = json!({"against": "1.0", "subjects": [{"name": "r", "claims": claims}]});
            Version::new(id.into(), id.into(), id.into(), "unreleased".into(), conformance(&rep).unwrap())
        };
        let mut vs = [
            // `c/b/y` is optional and `c/n` n/a: neither decides.
            at("v1", json!({"c/a": sup, "c/b/x": sup, "d/o": sup})),
            at("v2", json!({"c/a": sup, "c/b/x": {"state": "partial"}})),
            // `c`'s own claim against its parts, acknowledged.
            at("v3", json!({"c": {"state": "unsupported"}, "c/a": sup, "c/b/x": sup})),
            at("v4", json!({"e": sup})),
        ];
        let ack = json!({"subject": "r", "feature": "c", "version": 2}).as_object().unwrap().clone();
        applies(&mut vs, &features, &["1.0".to_string()]).unwrap();
        add_verdicts(&mut vs, &features, Some(std::slice::from_ref(&ack)));
        roll_up(&mut vs, &features, Some(&[ack]));
        let row = |v: &Version, f: &str, m: &str| v.norm.rows.get(&key(format!("r/{f}"), m)).map(|r| r.value.clone());
        let verdicts = |f: &str| vs.iter().map(|v| row(v, f, "verdict")).collect::<Vec<_>>();
        let s = |x: &str| Some(json!(x));
        assert_eq!(verdicts("c/b"), [s("proven"), s("regressed"), s("proven"), None]);
        assert_eq!(verdicts("c"), [s("proven"), s("regressed"), s("unsupported"), None]);
        assert_eq!(verdicts("d"), [None, None, None, None]);
        assert_eq!(vs[0].norm.shard["parts"]["r"]["c"], json!({"proven": ["c/a", "c/b"], "missing": []}));
        assert_eq!(vs[1].norm.shard["parts"]["r"]["c"], json!({"proven": ["c/a"], "missing": ["c/b"]}));
        assert_eq!(vs[0].norm.shard["subjects"]["r"].get("c"), None);
        assert_eq!(row(&vs[2], "c", "contradicted"), Some(json!(true)));
        assert_eq!(vs[2].norm.shard["subjects"]["r"]["c"]["flags"], json!({"contradicted": ["c/a", "c/b"]}));
        assert_eq!(row(&vs[2], "c", "state"), s("unsupported"));
        assert_eq!(row(&vs[0], "c", "state"), None);
    }

    /// `r`'s verdict on `f` at each of `vs`.
    fn verdicts_of(vs: &[Version], f: &str) -> Vec<Value> {
        vs.iter()
            .map(|v| v.norm.rows.get(&key(format!("r/{f}"), "verdict")).map_or(Value::Null, |r| r.value.clone()))
            .collect()
    }

    /// Versions of `r`, one per `(role, claims)`, judged by a catalog.
    fn with_roles(catalog: Value, reps: &[(Option<&str>, Value)], ledger: &[Value]) -> Result<Vec<Version>> {
        let features = catalog_map(&catalog).unwrap();
        let roles = role_map(&catalog, &features).unwrap();
        let mut cat = Catalog { features, roles, releases: Some(vec!["1.0".into()]) };
        let mut vs: Vec<Version> = reps
            .iter()
            .enumerate()
            .map(|(i, (role, claims))| {
                let mut subject = json!({"name": "r", "claims": claims});
                if let Some(role) = role {
                    subject["role"] = json!(role);
                }
                let rep = json!({"against": "1.0", "subjects": [subject]});
                Version::new(i.to_string(), i.to_string(), "d".into(), "c".into(), conformance(&rep).unwrap())
            })
            .collect();
        let mut ledger: Vec<Map<String, Value>> = ledger.iter().map(|e| e.as_object().unwrap().clone()).collect();
        judge(&mut vs, &mut cat, Some(&mut ledger), None)?;

        Ok(vs)
    }

    #[test]
    fn roles_decide_what_applies() {
        let catalog = json!({
            "feature": [{"id": "in"}, {"id": "gap"}, {"id": "out"}, {"id": "extra"}, {"id": "new", "since": "unreleased"}],
            "role": [{"id": "core", "features": ["in", "gap"], "replaces": ["kernel"]}]});
        let sup = json!({"state": "supported"});
        let claims = json!({"in": sup, "extra": sup, "gone": sup, "new": sup});
        let vs = with_roles(catalog.clone(), &[(Some("kernel"), claims), (Some("core"), json!({}))], &[]).unwrap();

        // The role's former id reads as it.
        assert_eq!(vs[0].norm.shard["roles"], json!({"r": "core"}));
        assert_eq!(verdicts_of(&vs, "in"), [json!("proven"), Value::Null]);
        // A gap inside the role stays one; outside it, `n/a`.
        assert_eq!(verdicts_of(&vs, "gap"), [Value::Null, Value::Null]);
        assert_eq!(verdicts_of(&vs, "out"), [json!(NA), json!(NA)]);
        // Claimed outside the role: its verdict, flagged. It was never owed, so dropping it isn't a regression.
        assert_eq!(verdicts_of(&vs, "extra"), [json!("proven"), json!(NA)]);
        assert_eq!(vs[0].norm.rows[&key("r/extra", OUT_OF_ROLE)].value, true);
        assert_eq!(vs[0].norm.shard["subjects"]["r"]["extra"]["flags"], json!({"out-of-role": ["core"]}));
        // Both reasons a feature doesn't apply are kept.
        let both = json!({"premature": ["unreleased"], "out-of-role": ["core"]});
        assert_eq!(vs[0].norm.shard["subjects"]["r"]["new"]["flags"], both);
        // A retired feature is in no role, and isn't flagged.
        assert_eq!(vs[0].norm.shard["subjects"]["r"]["gone"]["flags"], Value::Null);

        let err = with_roles(catalog, &[(Some("nope"), json!({}))], &[]).err().unwrap();
        assert!(err.contains("r's role nope isn't in the catalog"), "{err}");
        assert!(conformance(&json!({"subjects": [{"name": "r", "role": ""}]})).is_err());
    }

    #[test]
    fn a_role_cant_hide_a_drop() {
        let catalog = json!({"feature": [{"id": "in"}, {"id": "out"}, {"id": "new", "since": "unreleased"}],
                             "role": [{"id": "core", "features": ["in"]}]});
        let sup = json!({"state": "supported"});
        let all = json!({"in": sup, "out": sup, "new": sup});
        let some = json!({"in": sup});
        let core = Some("core");
        let run = |reps: &[(Option<&str>, Value)], ledger: &[Value]| with_roles(catalog.clone(), reps, ledger).unwrap();
        let ack = |v: u64| json!({"subject": "r", "feature": "out", "version": v});

        // Proven, then dropped as the subject takes a role without it.
        let drop = [(None, all.clone()), (core, some.clone()), (core, some.clone())];
        let vs = run(&drop, &[]);
        assert_eq!(verdicts_of(&vs, "out"), [json!("proven"), json!("regressed"), json!("regressed")]);
        // A feature newer than `against` never applied: `n/a`.
        assert_eq!(verdicts_of(&vs, "new"), [json!("proven"), json!(NA), json!(NA)]);
        assert_eq!(verdicts_of(&run(&drop, &[ack(1)]), "out"), [json!("proven"), json!(NA), json!(NA)]);
        assert_eq!(verdicts_of(&run(&drop, &[ack(2)]), "out"), [json!("proven"), json!("regressed"), json!(NA)]);
        // Still claimed for a while first: dropping it later is no different.
        let later = [(None, all.clone()), (core, all.clone()), (core, some.clone())];
        assert_eq!(verdicts_of(&run(&later, &[]), "out"), [json!("proven"), json!("proven"), json!("regressed")]);
        // Always in the role: it never answered for it.
        let always = [(core, all), (core, some)];
        assert_eq!(verdicts_of(&run(&always, &[]), "out"), [json!("proven"), json!(NA)]);
    }

    #[test]
    fn roles_and_parts() {
        let catalog = json!({
            "feature": [{"id": "c"}, {"id": "c/a", "parent": "c"}, {"id": "c/b", "parent": "c"},
                        {"id": "d"}, {"id": "d/a", "parent": "d"}],
            "role": [{"id": "half", "features": ["c/a"]}]});
        let sup = json!({"state": "supported"});
        let all = json!({"c/a": sup, "c/b": {"state": "partial"}, "d/a": sup});
        let half = json!({"c/a": sup});
        let vs = with_roles(catalog, &[(Some("half"), all.clone()), (None, all), (Some("half"), half)], &[]).unwrap();

        // `c/b` is outside the role, claimed or not, so `c` is what `c/a` is.
        assert_eq!(verdicts_of(&vs, "c"), [json!("proven"), json!("regressed"), json!("proven")]);
        assert_eq!(vs[2].norm.shard["parts"]["r"]["c"], json!({"proven": ["c/a"], "missing": []}));
        // `d` was proven by its part while the subject answered for it.
        assert_eq!(verdicts_of(&vs, "d"), [json!(NA), json!("proven"), json!("regressed")]);
        assert_eq!(verdicts_of(&vs, "d/a"), [json!("proven"), json!("proven"), json!("regressed")]);
    }

    #[test]
    fn acknowledged() {
        let run = |ledger: Option<Vec<Map<String, Value>>>| {
            let mut vs: Vec<Version> = ["supported", "partial", "supported", "partial"]
                .iter()
                .enumerate()
                .map(|(i, st)| {
                    let mut norm = Norm::default();
                    norm.row(key("s/f", "state"), json!(st), None, "state");
                    Version::new(i.to_string(), i.to_string(), "d".into(), "c".into(), norm)
                })
                .collect();
            add_verdicts(&mut vs, &Features::new(), ledger.as_deref());
            json!(vs.iter().map(|v| v.norm.rows[&key("s/f", "verdict")].value.clone()).collect::<Vec<_>>())
        };
        let ack = |vi: Value| json!({"subject": "s", "feature": "f", "version": vi}).as_object().unwrap().clone();
        assert_eq!(run(None), json!(["proven", "regressed", "proven", "regressed"]));
        // Forgotten from its version on; a later drop regresses again.
        assert_eq!(run(Some(vec![ack(json!(1))])), json!(["proven", "partial", "proven", "regressed"]));
        assert_eq!(run(Some(vec![ack(Value::Null)])), json!(["proven", "regressed", "proven", "regressed"]));
    }

    #[test]
    fn failing_contradicts_supported() {
        let claims = [
            ("ok", json!({"state": "supported", "level": "passes", "proven_by": ["a"], "failing": []})),
            ("bad", json!({"state": "supported", "level": "passes", "proven_by": ["a", "b"], "failing": ["b"]})),
            ("loose", json!({"state": "supported", "proven_by": ["a"], "failing": ["a"]})),
            ("part", json!({"state": "partial", "failing": ["b"]})),
        ];
        let rep =
            json!({"subjects": [{"name": "s", "claims": Map::from_iter(claims.clone().map(|(f, c)| (f.into(), c)))}]});
        let mut vs = vec![Version::new("0".into(), "0".into(), "d".into(), "c".into(), conformance(&rep).unwrap())];
        let features = catalog_map(&json!({"ladder": [{"id": "l", "levels": ["builds", "passes"]}],
            "feature": (["ok", "bad", "part"].map(|f| json!({"id": f, "ladder": "l", "requires": "passes"})))}))
        .unwrap();
        add_verdicts(&mut vs, &features, None);
        let n = &vs[0].norm;
        let row = |f: &str, m: &str| n.rows.get(&key(format!("s/{f}"), m)).map(|r| r.value.clone());
        assert_eq!(
            claims.clone().map(|(f, _)| row(f, "verdict")),
            [Some(json!("proven")), Some(json!("unproven")), Some(json!("unproven")), Some(json!("partial"))]
        );
        assert_eq!(claims.map(|(f, _)| row(f, "contradicted")), [None, Some(json!(true)), Some(json!(true)), None]);
        let flags = |f: &str| n.shard["subjects"]["s"][f]["flags"].clone();
        assert_eq!(
            (flags("ok"), flags("bad"), flags("part")),
            (Value::Null, json!({"contradicted": ["b"]}), Value::Null)
        );
    }

    #[test]
    fn weakened_when_proven_by_shrinks() {
        let run = |claims: &[Value], ledger: Option<Vec<Map<String, Value>>>| {
            let mut vs: Vec<Version> = claims
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let rep = json!({"subjects": [{"name": "s", "claims": {"f": c}}]});
                    Version::new(i.to_string(), i.to_string(), "d".into(), "c".into(), conformance(&rep).unwrap())
                })
                .collect();
            add_verdicts(&mut vs, &Features::new(), ledger.as_deref());
            vs.iter()
                .map(|v| {
                    (
                        v.norm.rows.contains_key(&key("s/f", "weakened")),
                        v.norm.shard["subjects"]["s"]["f"]["flags"].clone(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let sup = |ids: &[&str], failing: &[&str]| json!({"state": "supported", "proven_by": ids, "failing": failing});
        let shrinks = [sup(&["a", "b"], &[]), sup(&["a"], &[]), sup(&["a"], &[]), sup(&["a", "c"], &[])];
        let weak = |ids: &[&str]| (true, json!({"weakened": ids}));
        let clear = (false, Value::Null);
        assert_eq!(run(&shrinks, None), [clear.clone(), weak(&["b"]), clear.clone(), clear.clone()]);
        let ack = json!({"subject": "s", "feature": "f", "version": 1}).as_object().unwrap().clone();
        assert_eq!(run(&shrinks, Some(vec![ack])), [clear.clone(), clear.clone(), clear.clone(), clear.clone()]);
        // A failing test deleted: contradicted, then proven with less behind it.
        assert_eq!(
            run(&[sup(&["a", "c"], &["c"]), sup(&["a"], &[])], None),
            [(false, json!({"contradicted": ["c"]})), weak(&["c"])]
        );
        // Only a proven claim is flagged.
        assert_eq!(
            run(&[sup(&["a", "b"], &[]), json!({"state": "partial", "proven_by": ["a"]})], None),
            [clear.clone(), clear]
        );
    }

    #[test]
    fn catalog_tests_decide() {
        let run = |claims: &[Value]| {
            let mut vs: Vec<Version> = claims
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let rep = json!({"subjects": [{"name": "s", "claims": {"f": c}}]});
                    Version::new(i.to_string(), i.to_string(), "d".into(), "c".into(), conformance(&rep).unwrap())
                })
                .collect();
            let mut features = catalog_map(&json!({"ladder": [{"id": "l", "levels": ["builds", "passes"]}],
                "feature": [{"id": "f", "ladder": "l", "requires": "passes", "tests": ["t/a", "t/b"]}]}))
            .unwrap();
            expand_tests(&mut features, None).unwrap();
            add_verdicts(&mut vs, &features, None);
            vs.iter()
                .map(|v| {
                    let c = &v.norm.shard["subjects"]["s"]["f"];
                    (v.norm.rows[&key("s/f", "verdict")].value.clone(), c["absent"].clone(), c["flags"].clone())
                })
                .collect::<Vec<_>>()
        };
        let sup = |ids: &[&str]| json!({"state": "supported", "level": "passes", "proven_by": ids});
        assert_eq!(
            run(&[sup(&["t/a", "t/b", "x"]), sup(&["t/a"]), json!({"state": "partial", "proven_by": ["t/b"]})]),
            [
                (json!("proven"), json!([]), Value::Null),
                // Lost `t/b`: not `weakened`, since the catalog decides; `regressed`, since it was proven.
                (json!("regressed"), json!(["t/b"]), Value::Null),
                (json!("regressed"), json!(["t/a"]), Value::Null),
            ]
        );
    }
}
