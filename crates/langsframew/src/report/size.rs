//! A `size` report (DATA.md): bytes and gzip -9 bytes per artifact.
//! `commit` is $GITHUB_SHA, `run` the workflow run's URL.

use super::{Result, github_sha, or_none, run_url};
use crate::py::{obj, repr_str};
use flate2::{Compression, write::GzEncoder};
use indexmap::IndexMap;
use serde_json::{Map, Value};
use std::io::Write;
use std::path::Path;

/// `id=path` lines (blank lines and `#` comments skipped); each path a glob
/// that matches exactly one file.
pub fn parse_artifacts(text: &str) -> Result<IndexMap<String, String>> {
    let mut out = IndexMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (aid, pattern) = line.split_once('=').map_or(("", ""), |(a, p)| (a.trim(), p.trim()));
        if aid.is_empty() || pattern.is_empty() {
            return Err(format!("error: expected `id=path`, got {}", repr_str(line)));
        }
        if out.contains_key(aid) {
            return Err(format!("error: duplicate artifact id {aid}"));
        }
        let opts = glob::MatchOptions {
            case_sensitive: true,
            require_literal_separator: true,
            require_literal_leading_dot: true,
        };
        let mut matches: Vec<String> = glob::glob_with(pattern, opts)
            .map_err(|e| format!("error: {aid}: {}: {e}", repr_str(pattern)))?
            .filter_map(|p| p.ok())
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        matches.sort();
        if matches.len() != 1 {
            return Err(format!(
                "error: {aid}: {} matches {} files, expected exactly one",
                repr_str(pattern),
                matches.len()
            ));
        }
        out.insert(aid.to_string(), matches.remove(0));
    }
    if out.is_empty() {
        return Err("error: no artifacts given".into());
    }
    Ok(out)
}

fn gzip_len(data: &[u8]) -> usize {
    let mut e = GzEncoder::new(Vec::new(), Compression::new(9));
    e.write_all(data).expect("writing to a Vec");
    e.finish().expect("writing to a Vec").len()
}

pub fn build(
    artifacts: &IndexMap<String, String>,
    commit: Value,
    run: Option<String>,
    toolchain: &str,
) -> Result<Value> {
    let mut sizes = Map::new();
    for (aid, path) in artifacts {
        let data = std::fs::read(path).map_err(|e| format!("error: {aid}: {path}: {e}"))?;
        sizes.insert(aid.clone(), obj([("bytes", data.len().into()), ("gzip_bytes", gzip_len(&data).into())]));
    }
    Ok(obj([
        ("format", 1.into()),
        ("commit", commit),
        ("toolchain", or_none(toolchain)),
        ("run", run.map_or(Value::Null, Value::from)),
        ("artifacts", Value::Object(sizes)),
    ]))
}

pub fn main(output: &Path, artifacts: &str, toolchain: &str) -> Result<()> {
    let report = build(&parse_artifacts(artifacts)?, github_sha(), run_url(), toolchain)?;
    super::write(output, &report, true)?;
    let sizes: Vec<String> = report["artifacts"]
        .as_object()
        .expect("artifacts")
        .iter()
        .map(|(k, v)| format!("{k} {}B", v["bytes"]))
        .collect();
    println!("wrote {}: {}", output.display(), sizes.join(", "));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("t")).unwrap();
        std::fs::write(d.path().join("t/a.so"), vec![b'x'; 5000]).unwrap();
        std::fs::write(d.path().join("t/b-123.wasm"), [0u8; 10]).unwrap();
        let p = |rel: &str| d.path().join(rel).to_string_lossy().into_owned();
        let arts =
            parse_artifacts(&format!("ffi/cdylib={}\n\n# c\nffi/wasm={}\n", p("t/a.so"), p("t/b-*.wasm"))).unwrap();
        let rep = build(&arts, "abc".into(), Some("http://run".into()), "").unwrap();
        assert!(parse_artifacts(&format!("x={}", p("t/*"))).is_err());
        assert!(parse_artifacts(&format!("x={}", p("t/nope"))).is_err());
        assert_eq!(rep["artifacts"]["ffi/cdylib"]["bytes"], 5000);
        assert!(rep["artifacts"]["ffi/cdylib"]["gzip_bytes"].as_u64().unwrap() < 100);
        assert_eq!(rep["artifacts"]["ffi/wasm"]["bytes"], 10);
        assert_eq!((&rep["format"], &rep["commit"], &rep["toolchain"]), (&1.into(), &"abc".into(), &Value::Null));
    }
}
