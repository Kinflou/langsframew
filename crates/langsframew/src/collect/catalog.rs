//! Catalogs (DATA.md "Catalogs") and ledgers (DATA.md "Ledgers").

use serde_json::{Map, Value, json};

type Result<T> = std::result::Result<T, String>;

/// `key`: the list of tables, none when absent.
fn tables<'a>(doc: &'a Value, key: &str) -> Result<Vec<&'a Map<String, Value>>> {
    match doc.get(key) {
        None => Ok(Vec::new()),
        Some(Value::Array(a)) => {
            a.iter().map(|x| x.as_object().ok_or(format!("`{key}` is not an array of tables"))).collect()
        }
        Some(_) => Err(format!("`{key}` is not an array of tables")),
    }
}

/// A non-empty string field, or None.
fn text(t: &Map<String, Value>, k: &str) -> Option<String> {
    t.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
}

/// `{id: {title, description, requires, levels}}` from a features list or a
/// JSON catalog: a catalog whose features are under `features`.
pub fn feature_map(doc: &Value) -> Result<Map<String, Value>> {
    let items = doc.get("features").filter(|f| f.is_array()).ok_or("no `features` list")?;
    let mut doc = doc.as_object().cloned().unwrap_or_default();
    doc.insert("feature".into(), items.clone());
    catalog_map(&Value::Object(doc))
}

/// `{id: {title, description, requires, levels}}` from a catalog.
pub fn catalog_map(doc: &Value) -> Result<Map<String, Value>> {
    let mut ladders: Map<String, Value> = Map::new();
    for lad in tables(doc, "ladder")? {
        let levels: Vec<&str> =
            lad.get("levels").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        let distinct = levels.iter().enumerate().all(|(i, l)| !levels[..i].contains(l));
        let n = lad.get("levels").and_then(Value::as_array).map_or(0, Vec::len);
        match lad.get("id").and_then(Value::as_str) {
            Some(id) if n > 0 && levels.len() == n && distinct => ladders.insert(id.into(), json!(levels)),
            _ => return Err(format!("ladder {:?}: needs an `id` and distinct `levels`", lad.get("id"))),
        };
    }
    let mut out = Map::new();
    for f in tables(doc, "feature")? {
        let fid = text(f, "id")
            .filter(|id| !out.contains_key(id))
            .ok_or(format!("feature {:?}: needs a unique `id`", f.get("id")))?;
        let levels = match f.get("ladder") {
            None => &Value::Null,
            Some(l) => l.as_str().and_then(|l| ladders.get(l)).ok_or(format!("feature {fid}: unknown ladder {l}"))?,
        };
        let requires = f.get("requires").cloned().unwrap_or(Value::Null);
        if !requires.is_null() && !levels.as_array().is_some_and(|ls| ls.contains(&requires)) {
            return Err(format!("feature {fid}: `requires` must be a level of its ladder"));
        }
        let title = f.get("title").cloned().unwrap_or_else(|| json!(fid));
        out.insert(
            fid,
            json!({"title": title, "description": f.get("description"), "requires": requires, "levels": levels}),
        );
    }
    Ok(out)
}

/// The accepted-regressions ledger's entries, without their version.
pub fn normalise_ledger(doc: &Value) -> Result<Vec<Map<String, Value>>> {
    let mut out = Vec::new();
    for kind in ["accepted", "removed"] {
        for e in tables(doc, kind)? {
            let (Some(pr), Some(bench)) = (e.get("pr").and_then(Value::as_i64), e.get("bench").and_then(Value::as_str))
            else {
                return Err(format!("a `{kind}` entry without `pr` or `bench`"));
            };
            let max = e.get("max_percent").filter(|m| kind == "accepted" && m.is_number());
            let renamed = text(e, "renamed_to").filter(|_| kind == "removed");
            let entry = json!({"kind": kind, "pr": pr, "bench": bench, "max_percent": max, "renamed_to": renamed, "reason": text(e, "reason")});
            out.push(entry.as_object().expect("an object").clone());
        }
    }
    Ok(out)
}

/// A conformance ledger's `acknowledged` entries, without their version.
pub fn normalise_acknowledged(doc: &Value) -> Result<Vec<Map<String, Value>>> {
    tables(doc, "acknowledged")?
        .into_iter()
        .map(|e| {
            let (subject, feature) =
                (e.get("subject").and_then(Value::as_str), e.get("feature").and_then(Value::as_str));
            let (pr, commit) = (e.get("pr"), e.get("commit"));
            let ok = subject.is_some()
                && feature.is_some()
                && pr.is_some() != commit.is_some()
                && pr.is_none_or(Value::is_i64)
                && commit.is_none_or(Value::is_string);
            if !ok {
                return Err("an `acknowledged` entry needs `subject`, `feature`, and `pr` or `commit`".to_string());
            }
            let entry = json!({"kind": "acknowledged", "subject": subject, "feature": feature,
                               "pr": pr, "commit": commit, "reason": text(e, "reason")});
            Ok(entry.as_object().expect("an object").clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_errors() {
        let lad = json!([{"id": "l", "levels": ["a", "b"]}]);
        for doc in [
            json!({"ladder": [{"id": "l", "levels": []}]}),
            json!({"ladder": [{"id": "l", "levels": ["a", "a"]}]}),
            json!({"ladder": lad, "feature": [{"id": "f", "ladder": "nope"}]}),
            json!({"ladder": lad, "feature": [{"id": "f", "ladder": "l", "requires": "c"}]}),
            json!({"ladder": lad, "feature": [{"id": "f", "requires": "a"}]}),
            json!({"ladder": lad, "feature": [{"id": "f"}, {"id": "f"}]}),
        ] {
            assert!(catalog_map(&doc).is_err(), "{doc}");
        }
    }

    #[test]
    fn json_catalogs_carry_ladders() {
        let doc = json!({"ladder": [{"id": "l", "levels": ["a", "b"]}],
                         "features": [{"id": "f", "title": "F", "ladder": "l", "requires": "b"}, {"id": "g"}]});
        let m = feature_map(&doc).unwrap();
        assert_eq!(m["f"], json!({"title": "F", "description": null, "requires": "b", "levels": ["a", "b"]}));
        assert_eq!(m["g"]["levels"], Value::Null);
        assert!(feature_map(&json!({"features": [{"id": "f", "ladder": "l"}]})).is_err());
    }

    #[test]
    fn acknowledged_errors() {
        for doc in [
            json!({"acknowledged": [{"subject": "s", "feature": "f"}]}),
            json!({"acknowledged": [{"subject": "s", "feature": "f", "pr": 1, "commit": "a"}]}),
            json!({"acknowledged": [{"subject": "s", "feature": "f", "pr": true}]}),
            json!({"acknowledged": [{"feature": "f", "pr": 1}]}),
            json!({"acknowledged": {}}),
        ] {
            assert!(normalise_acknowledged(&doc).is_err(), "{doc}");
        }
    }
}
