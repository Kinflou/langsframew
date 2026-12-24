//! A `size` report (DATA.md): bytes and gzip -9 bytes per artifact, and per
//! target for an artifact built for several.
//! `commit` is $GITHUB_SHA, `run` the workflow run's URL.

//
use std::io::Write;
use std::path::PathBuf;

//
use super::{github_sha, or_none, run_url};
use crate::Result;

//
use flate2::{Compression, write::GzEncoder};
use serde_json::{Value, json};

/// `id=path` or `id@target=path` lines (blank lines and `#` comments skipped),
/// each path a glob matching exactly one file: `[(id or id@target, path)]`.
pub fn parse_artifacts(text: &str) -> Result<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = Vec::new();

    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (aid, pattern) = line.split_once('=').map(|(a, p)| (a.trim(), p.trim())).unwrap_or_default();
        if aid.is_empty() || pattern.is_empty() {
            return Err(format!("error: expected `id=path` or `id@target=path`, got {line:?}"));
        }
        if aid.split_once('@').is_some_and(|(a, t)| a.is_empty() || t.is_empty() || t.contains(['/', '@'])) {
            return Err(format!("error: expected `id@target`, a target's name without `/` or `@`, got {aid:?}"));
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
    let mut sizes = json!({});

    for (aid, path) in artifacts {
        let data = std::fs::read(path).map_err(|e| format!("error: {aid}: {path}: {e}"))?;
        let mut gz = GzEncoder::new(Vec::new(), Compression::best());
        gz.write_all(&data).expect("writing to memory");
        let gzip_bytes = gz.finish().expect("writing to memory").len();
        // An artifact may have a size of its own beside its targets'.
        let of = match aid.split_once('@') {
            Some((id, target)) => &mut sizes[id]["targets"][target],
            None => &mut sizes[aid.as_str()],
        };
        of["bytes"] = data.len().into();
        of["gzip_bytes"] = gzip_bytes.into();
    }

    Ok(json!({"format": 1, "commit": commit, "toolchain": or_none(toolchain), "run": run, "artifacts": sizes}))
}

#[derive(clap::Args)]
pub struct Args {
    #[arg(long)]
    pub output: PathBuf,

    /// One `id=path` per line, or `id@target=path` for an artifact built for
    /// several targets; a path may be a glob matching exactly one file.
    #[arg(long)]
    pub artifacts: String,
    #[arg(long, default_value = "")]
    pub toolchain: String,
}

pub fn main(a: &Args) -> Result<()> {
    let report = build(&parse_artifacts(&a.artifacts)?, github_sha(), run_url(), &a.toolchain)?;
    super::write(&a.output, &report)?;
    let mut sizes = Vec::new();
    for (id, a) in report["artifacts"].as_object().into_iter().flatten() {
        sizes.extend(a["bytes"].as_u64().map(|b| format!("{id} {b}B")));
        let targets = a["targets"].as_object().into_iter().flatten();
        sizes.extend(targets.map(|(t, a)| format!("{id}@{t} {}B", a["bytes"])));
    }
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
        for bad in ["@t", "x@", "x@a/b", "x@a@b"] {
            assert!(parse_artifacts(&format!("{bad}={}", p("t/a.so"))).is_err(), "{bad}");
        }
        assert!(parse_artifacts(&format!("x={}", p("t/nope"))).is_err());
        assert_eq!(rep["artifacts"]["ffi/cdylib"]["bytes"], 5000);
        assert!(rep["artifacts"]["ffi/cdylib"]["gzip_bytes"].as_u64().unwrap() < 100);
        assert_eq!(rep["artifacts"]["ffi/wasm"]["bytes"], 10);

        let arts = format!("cli@x86_64-linux={}\ncli@wasm32={}", p("t/a.so"), p("t/b-*.wasm"));
        let by_target = build(&parse_artifacts(&arts).unwrap(), None, None, "").unwrap();
        let cli = &by_target["artifacts"]["cli"];
        assert_eq!(
            (&cli["targets"]["x86_64-linux"]["bytes"], &cli["targets"]["wasm32"]["bytes"]),
            (&json!(5000), &json!(10))
        );
        assert!(cli.get("bytes").is_none());
        assert_eq!((&rep["format"], &rep["commit"], &rep["toolchain"]), (&json!(1), &json!("abc"), &Value::Null));
    }
}
