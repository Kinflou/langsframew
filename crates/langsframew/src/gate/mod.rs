//! Gates: what a pull request's CI can check against its base, with the
//! repository's ledger as the record of what it lets through. Each writes a
//! Markdown summary and, under GitHub Actions, annotations; the exit status is
//! the verdict. They're optional: the site never depends on them.

pub mod bench;

//
use std::path::{Path, PathBuf};

/// A path as the repository names it: relative to `$GITHUB_WORKSPACE` when
/// it's in it, so an annotation lands on the file.
fn in_repo(path: &Path) -> String {
    let workspace = std::env::var_os("GITHUB_WORKSPACE").map(PathBuf::from);
    let relative = workspace.and_then(|w| path.strip_prefix(w).ok().map(Path::to_path_buf));

    relative.unwrap_or_else(|| path.to_path_buf()).display().to_string()
}

/// Print a workflow command (`::error file=…,line=…,title=…::message`), under
/// GitHub Actions only.
fn annotate(level: &str, file: Option<(&str, Option<usize>)>, title: &str, message: &str) {
    if std::env::var("GITHUB_ACTIONS").as_deref() != Ok("true") {
        return;
    }

    let property = |s: &str| escape(s).replace(':', "%3A").replace(',', "%2C");
    let mut props = Vec::new();
    if let Some((path, line)) = file {
        props.push(format!("file={}", property(path)));
        props.extend(line.map(|l| format!("line={l}")));
    }
    props.push(format!("title={}", property(title)));

    println!("::{level} {}::{}", props.join(","), escape(message));
}

/// A workflow command's text, with `%` and line breaks escaped.
fn escape(s: &str) -> String {
    s.replace('%', "%25").replace('\r', "%0D").replace('\n', "%0A")
}

/// A Markdown table cell: one line, `|` escaped.
fn cell(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").replace('|', "\\|")
}
