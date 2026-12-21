use clap::{Parser, Subcommand};
use langsframew::{collect, publish, report, synthetic};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::ExitCode;

/// What a language and its implementations can prove, version by version.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Read the report histories a sources file names and write the dataset (DATA.md).
    Collect {
        /// YAML, or TOML when it ends `.toml` [default: sources.yaml, else sources.toml]
        #[arg(long)]
        sources: Option<PathBuf>,
        #[arg(long)]
        out: PathBuf,
        /// Where to keep blobless clones between runs.
        #[arg(long, default_value = ".cache/repos")]
        cache: PathBuf,
        /// Read a checkout you already have instead of cloning the repository NAME.
        #[arg(long = "local", value_name = "NAME=PATH")]
        locals: Vec<String>,
        /// Exit 1 when any source is unpublished.
        #[arg(long)]
        strict: bool,
        /// Don't call the GitHub API: ci sources are unpublished.
        #[arg(long)]
        no_network: bool,
    },
    /// Write a synthetic dataset in the real format, for the site's performance budget.
    Synthetic {
        /// Multiplies both versions and metrics.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
        scale: u32,
        #[arg(long)]
        out: PathBuf,
    },
    /// Write a report for `publish`.
    #[command(subcommand)]
    Report(Report),
    /// Commit reports to the `reports` branch, where the collector reads them.
    Publish {
        #[arg(required = true)]
        reports: Vec<PathBuf>,
        #[arg(long, default_value = "reports")]
        branch: String,
        /// A file to publish as the branch's README.md.
        #[arg(long)]
        readme: Option<PathBuf>,
        /// Build the commit and print it, but push nothing.
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum Report {
    /// A `size` report: bytes and gzip -9 bytes per artifact.
    Size {
        #[arg(long)]
        output: PathBuf,
        /// One `id=path` per line; a path may be a glob matching exactly one file.
        #[arg(long)]
        artifacts: String,
        #[arg(long, default_value = "")]
        toolchain: String,
    },
    /// A `compile` report from cargo's `--timings` report.
    RustCompile {
        #[arg(long)]
        output: PathBuf,
        #[arg(long, default_value = "github-hosted")]
        runner: String,
        /// The cargo build arguments, which name the profile.
        #[arg(long, default_value = "--release", allow_hyphen_values = true)]
        profile: String,
        #[arg(long, default_value = "")]
        toolchain: String,
        /// The timing report to read (default: the target directory's latest).
        #[arg(long)]
        timings: Option<PathBuf>,
    },
    /// A `coverage` report from `cargo llvm-cov --json --summary-only`.
    RustCoverage {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        output: PathBuf,
        #[arg(long, default_value = "")]
        tool: String,
        #[arg(long, default_value = "")]
        toolchain: String,
    },
    /// A `fuzz` report from cargo-fuzz runs.
    #[command(subcommand)]
    Fuzz(Fuzz),
}

#[derive(Subcommand)]
enum Fuzz {
    /// Record one target's run as a fragment.
    Target {
        #[arg(long)]
        name: String,
        #[arg(long)]
        log: PathBuf,
        #[arg(long)]
        corpus: PathBuf,
        #[arg(long)]
        artifacts: PathBuf,
        #[arg(long, allow_negative_numbers = true)]
        wall_seconds: u64,
        #[arg(long)]
        toolchain: String,
        /// The target's file, from the repository's root; else git's one `**/fuzz_targets/<name>.rs`.
        #[arg(long)]
        source: Option<String>,
        #[arg(long)]
        out: PathBuf,
    },
    /// Record the property tests' verdicts as a fragment.
    Proptest {
        #[arg(long)]
        log: PathBuf,
        #[arg(long, allow_negative_numbers = true)]
        cases: u64,
        #[arg(long)]
        out: PathBuf,
    },
    /// Write the report from the fragments.
    Combine {
        #[arg(long)]
        commit: String,
        #[arg(long)]
        run: String,
        /// ISO 8601 UTC; defaults to now.
        #[arg(long)]
        date: Option<String>,
        #[arg(long)]
        fragments: PathBuf,
        /// Targets that must appear; missing ones get an error entry.
        #[arg(long, num_args = 0..)]
        expect: Vec<String>,
        #[arg(long)]
        report: PathBuf,
        #[arg(long)]
        markdown: Option<PathBuf>,
        /// The report's `runtime` field (e.g. `rust`); left out when not given.
        #[arg(long)]
        subject: Option<String>,
    },
}

fn done(r: Result<(), String>) -> ExitCode {
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Cmd::Collect { sources, out, cache, locals, strict, no_network } => {
            let mut map = HashMap::new();
            for item in locals {
                match item.split_once('=') {
                    Some((name, path)) if !name.is_empty() && !path.is_empty() => {
                        map.insert(name.to_string(), PathBuf::from(path));
                    }
                    _ => {
                        eprintln!("error: --local expects name=path, got {item:?}");
                        return ExitCode::from(2);
                    }
                }
            }
            let sources = sources.unwrap_or_else(|| {
                let yaml = PathBuf::from("sources.yaml");
                if yaml.exists() { yaml } else { PathBuf::from("sources.toml") }
            });
            let opts = collect::Options { sources, out, cache, locals: map, strict, network: !no_network };
            ExitCode::from(collect::run(&opts, None) as u8)
        }
        Cmd::Synthetic { scale, out } => done(synthetic::build(&out, scale as usize).map_err(|e| e.to_string())),
        Cmd::Report(r) => done(match r {
            Report::Size { output, artifacts, toolchain } => report::size::main(&output, &artifacts, &toolchain),
            Report::RustCompile { output, runner, profile, toolchain, timings } => {
                report::compile::main(&output, &runner, &profile, &toolchain, timings.as_deref())
            }
            Report::RustCoverage { input, output, tool, toolchain } => {
                report::coverage::main(&input, &output, &tool, &toolchain)
            }
            Report::Fuzz(f) => match f {
                Fuzz::Target { name, log, corpus, artifacts, wall_seconds, toolchain, source, out } => {
                    report::fuzz::target(&report::fuzz::Target {
                        name: &name,
                        log: &log,
                        corpus: &corpus,
                        artifacts: &artifacts,
                        wall_seconds,
                        toolchain: &toolchain,
                        source: source.as_deref(),
                        out: &out,
                    })
                }
                Fuzz::Proptest { log, cases, out } => report::fuzz::proptest(&log, cases, &out),
                Fuzz::Combine { commit, run, date, fragments, expect, report, markdown, subject } => {
                    report::fuzz::combine(&report::fuzz::Combine {
                        commit: &commit,
                        run: &run,
                        date: date.as_deref(),
                        fragments: &fragments,
                        expect: &expect,
                        report: &report,
                        markdown: markdown.as_deref(),
                        subject: subject.as_deref(),
                    })
                }
            },
        }),
        Cmd::Publish { reports, branch, readme, dry_run } => {
            done(publish::main(&reports, &branch, readme.as_deref(), dry_run))
        }
    }
}
