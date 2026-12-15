//! Catalogs (DATA.md "Catalogs") and ledgers (DATA.md "Ledgers").

use crate::py::{obj, str_or_none};
use serde_json::{Map, Value};

type Result<T> = std::result::Result<T, String>;

fn feature(title: Value, description: Value, requires: Value, levels: Value) -> Value {
    obj([("title", title), ("description", description), ("requires", requires), ("levels", levels)])
}

/// `{id: {title, description, requires, levels}}` from a features list or a
/// features file, which have no ladders.
pub fn feature_map(doc: &Value) -> Result<Map<String, Value>> {
    let Some(items) = doc.get("features").and_then(Value::as_array) else {
        return Err("no `features` list".into());
    };
    let mut out = Map::new();
    for f in items {
        let Some(f) = f.as_object() else { return Err("a feature is not an object".into()) };
        let Some(Value::String(id)) = f.get("id") else { return Err("a feature needs a string `id`".into()) };
        let get = |k: &str| f.get(k).cloned().unwrap_or(Value::Null);
        out.insert(id.clone(), feature(get("title"), get("description"), Value::Null, Value::Null));
    }
    Ok(out)
}

fn tables<'a>(doc: &'a Value, key: &str) -> Result<Vec<&'a Map<String, Value>>> {
    match doc.get(key) {
        None => Ok(Vec::new()),
        Some(Value::Array(a)) => {
            a.iter().map(|x| x.as_object().ok_or(format!("`{key}` is not an array of tables"))).collect()
        }
        Some(_) => Err(format!("`{key}` is not an array of tables")),
    }
}

/// `{id: {title, description, requires, levels}}` from a catalog.
pub fn catalog_map(doc: &Value) -> Result<Map<String, Value>> {
    let mut ladders: Map<String, Value> = Map::new();
    for lad in tables(doc, "ladder")? {
        let id = lad.get("id").and_then(Value::as_str);
        let levels = lad.get("levels").and_then(Value::as_array);
        let ok = match (id, levels) {
            (Some(_), Some(ls)) => {
                let strs: Vec<&str> = ls.iter().filter_map(Value::as_str).collect();
                !ls.is_empty() && strs.len() == ls.len() && strs.iter().enumerate().all(|(i, s)| !strs[..i].contains(s))
            }
            _ => false,
        };
        if !ok {
            let shown = lad.get("id").map_or("None".to_string(), crate::py::py_repr);
            return Err(format!("ladder {shown}: needs an `id` and distinct `levels`"));
        }
        ladders.insert(id.expect("checked").to_string(), lad["levels"].clone());
    }
    let mut out = Map::new();
    for f in tables(doc, "feature")? {
        let fid = match f.get("id") {
            Some(Value::String(s)) if !s.is_empty() && !out.contains_key(s) => s.clone(),
            other => {
                let shown = other.map_or("None".to_string(), crate::py::py_repr);
                return Err(format!("feature {shown}: needs a unique `id`"));
            }
        };
        let ladder = f.get("ladder");
        let ladder_levels = match ladder {
            None => None,
            Some(l) => match l.as_str().and_then(|l| ladders.get(l)) {
                Some(ls) => Some(ls),
                None => return Err(format!("feature {fid}: unknown ladder {}", crate::py::py_repr(l))),
            },
        };
        let req = f.get("requires");
        if let Some(req) = req {
            let on_ladder = ladder_levels.and_then(Value::as_array).is_some_and(|ls| ls.contains(req));
            if !on_ladder {
                return Err(format!("feature {fid}: `requires` must be a level of its ladder"));
            }
        }
        let title = f.get("title").cloned().unwrap_or_else(|| Value::String(fid.clone()));
        let description = f.get("description").cloned().unwrap_or(Value::Null);
        let levels = ladder_levels.cloned().unwrap_or(Value::Null);
        out.insert(fid, feature(title, description, req.cloned().unwrap_or(Value::Null), levels));
    }
    Ok(out)
}

fn pr_of(e: &Map<String, Value>) -> Option<i64> {
    e.get("pr").and_then(Value::as_i64)
}

/// The accepted-regressions ledger's entries, without their version.
pub fn normalise_ledger(doc: &Value) -> Result<Vec<Map<String, Value>>> {
    if !doc.is_object() {
        return Err("not a table".into());
    }
    let mut out = Vec::new();
    for kind in ["accepted", "removed"] {
        let entries = match doc.get(kind) {
            None => &Vec::new(),
            Some(Value::Array(a)) => a,
            Some(_) => return Err(format!("`{kind}` is not an array of tables")),
        };
        for e in entries {
            let e = e.as_object().filter(|e| e.get("bench").is_some_and(Value::is_string) && pr_of(e).is_some());
            let Some(e) = e else { return Err(format!("a [[{kind}]] entry without `pr` or `bench`")) };
            let max = match e.get("max_percent") {
                Some(x @ Value::Number(_)) if kind == "accepted" => x.clone(),
                _ => Value::Null,
            };
            let renamed = if kind == "removed" { str_or_none(e.get("renamed_to")) } else { None };
            out.push(
                obj([
                    ("kind", kind.into()),
                    ("pr", e["pr"].clone()),
                    ("bench", e["bench"].clone()),
                    ("max_percent", max),
                    ("renamed_to", crate::py::opt(&renamed)),
                    ("reason", crate::py::opt(&str_or_none(e.get("reason")))),
                ])
                .as_object()
                .expect("an object")
                .clone(),
            );
        }
    }
    Ok(out)
}

/// A conformance ledger's `[[acknowledged]]` entries, without their version.
pub fn normalise_acknowledged(doc: &Value) -> Result<Vec<Map<String, Value>>> {
    if !doc.is_object() {
        return Err("not a table".into());
    }
    let entries = match doc.get("acknowledged") {
        None => &Vec::new(),
        Some(Value::Array(a)) => a,
        Some(_) => return Err("`acknowledged` is not an array of tables".into()),
    };
    let bad = || "an [[acknowledged]] entry needs `subject`, `feature`, and `pr` or `commit`".to_string();
    let mut out = Vec::new();
    for e in entries {
        let Some(e) = e.as_object() else { return Err(bad()) };
        if !e.get("subject").is_some_and(Value::is_string) || !e.get("feature").is_some_and(Value::is_string) {
            return Err(bad());
        }
        let (pr, commit) = (e.get("pr").filter(|x| !x.is_null()), e.get("commit").filter(|x| !x.is_null()));
        if pr.is_some() == commit.is_some()
            || pr.is_some_and(|p| p.as_i64().is_none())
            || commit.is_some_and(|c| !c.is_string())
        {
            return Err(bad());
        }
        out.push(
            obj([
                ("kind", "acknowledged".into()),
                ("subject", e["subject"].clone()),
                ("feature", e["feature"].clone()),
                ("pr", pr.cloned().unwrap_or(Value::Null)),
                ("commit", commit.cloned().unwrap_or(Value::Null)),
                ("reason", crate::py::opt(&str_or_none(e.get("reason")))),
            ])
            .as_object()
            .expect("an object")
            .clone(),
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
