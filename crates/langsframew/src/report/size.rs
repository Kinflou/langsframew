//! A `size` report (DATA.md): bytes and gzip -9 bytes per artifact.
//! `commit` is $GITHUB_SHA, `run` the workflow run's URL.

//
use std::io::Write;
use std::path::PathBuf;

//
use super::{github_sha, or_none, run_url};
use crate::Result;

//
use flate2::{Compression, write::GzEncoder};
use serde_json::{Map, Value, json};

/// `id=path` lines (blank lines and `#` comments skipped), each path a glob
/// matching exactly one file: `[(id, path)]`.
pub fn parse_artifacts(text: &str) -> Result<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = Vec::new();

    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (aid, pattern) = line.split_once('=').map(|(a, p)| (a.trim(), p.trim())).unwrap_or_default();
        if aid.is_empty() || pattern.is_empty() {
            return Err(format!("error: expected `id=path`, got {line:?}"));
        }

        if out.iter().any(|(a, _)| a == aid) {
            return Err(format!("error: duplicate artifact id {aid}"));
        }

        let opts = glob::MatchOptions {
            case_sensitive: true,
            require_literal_separator: true,
            require_literal_leading_dot: true,
        };

        let matches: Vec<_> =
            glob::glob_with(pattern, opts).map_err(|e| format!("error: {aid}: {e}"))?.flatten().collect();
        let [one] = &matches[..] else {
            return Err(format!("error: {aid}: {pattern:?} matches {} files, expected exactly one", matches.len()));
        };

        out.push((aid.to_string(), one.to_string_lossy().into_owned()));
    }

    if out.is_empty() {
        return Err("error: no artifacts given".into());
    }

    Ok(out)
}

pub fn build(
    artifacts: &[(String, String)],
    commit: Option<String>,
    run: Option<String>,
    toolchain: &str,
) -> Result<Value> {
    let mut sizes = Map::new();

    for (aid, path) in artifacts {
        let data = std::fs::read(path).map_err(|e| format!("error: {aid}: {path}: {e}"))?;
        let mut gz = GzEncoder::new(Vec::new(), Compression::best());
        gz.write_all(&data).expect("writing to memory");
        let gzip_bytes = gz.finish().expect("writing to memory").len();
        sizes.insert(aid.clone(), json!({"bytes": data.len(), "gzip_bytes": gzip_bytes}));
    }

    Ok(json!({"format": 1, "commit": commit, "toolchain": or_none(toolchain), "run": run, "artifacts": sizes}))
}

#[derive(clap::Args)]
pub struct Args {
    #[arg(long)]
    pub output: PathBuf,

    /// One `id=path` per line; a path may be a glob matching exactly one file.
    #[arg(long)]
    pub artifacts: String,
    #[arg(long, default_value = "")]
    pub toolchain: String,
}

pub fn main(a: &Args) -> Result<()> {
    let report = build(&parse_artifacts(&a.artifacts)?, github_sha(), run_url(), &a.toolchain)?;
    super::write(&a.output, &report)?;
    let sizes: Vec<String> =
        report["artifacts"].as_object().into_iter().flatten().map(|(k, v)| format!("{k} {}B", v["bytes"])).collect();
    println!("wrote {}: {}", a.output.display(), sizes.join(", "));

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
        let rep = build(&arts, Some("abc".into()), Some("http://run".into()), "").unwrap();
        assert!(parse_artifacts(&format!("x={}", p("t/*"))).is_err());
        assert!(parse_artifacts(&format!("x={}", p("t/nope"))).is_err());
        assert_eq!(rep["artifacts"]["ffi/cdylib"]["bytes"], 5000);
        assert!(rep["artifacts"]["ffi/cdylib"]["gzip_bytes"].as_u64().unwrap() < 100);
        assert_eq!(rep["artifacts"]["ffi/wasm"]["bytes"], 10);
        assert_eq!((&rep["format"], &rep["commit"], &rep["toolchain"]), (&json!(1), &json!("abc"), &Value::Null));
    }
}
