//
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::ExitCode;

//
use langsframew::{collect, gate, publish, report, synthetic};

//
use clap::{Parser, Subcommand};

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
        /// YAML or JSON.
        #[arg(long, default_value = "sources.yaml")]
        sources: PathBuf,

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

    /// Check a pull request against its base; the exit status is the verdict.
    #[command(subcommand)]
    Gate(Gate),

    /// Commit reports to the `reports` branch, where the collector reads them.
    Publish {
        #[arg(required = true)]
        reports: Vec<PathBuf>,

        #[arg(long, default_value = "reports")]
        branch: String,

        /// A file to publish as the branch's README.md.
        #[arg(long)]
        readme: Option<PathBuf>,

        /// The reports are claims reports with some of their columns: replace
        /// those in the published ones, and keep the others.
        #[arg(long)]
        merge: bool,

        /// Build the commit and print it, but push nothing.
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum Report {
    /// A `size` report: bytes and gzip -9 bytes per artifact.
    Size(report::size::Args),

    /// A `compile` report from cargo's `--timings` report.
    RustCompile(report::compile::Args),

    /// A `coverage` report from `cargo llvm-cov --json --summary-only`.
    RustCoverage(report::coverage::Args),

    /// A `bench` report from Gungraun's summaries and Criterion's estimates.
    RustBench(report::bench::Args),

    /// The workspace's bench targets, `<package> <bench>` per line (for the bench actions).
    #[command(hide = true)]
    RustBenchTargets,

    /// The `gungraun-runner` version the workspace needs: its `gungraun`'s (for the bench actions).
    #[command(hide = true)]
    RustBenchRunner,

    /// One `bench` or `size` report from several of the same commit, such as one per target.
    Merge(report::merge::Args),

    /// A `fuzz` report from cargo-fuzz runs.
    #[command(subcommand)]
    Fuzz(Fuzz),
}

#[derive(Subcommand)]
enum Gate {
    /// The head's bench report against the base's, by the limits in the base's ledger.
    Bench(gate::bench::Args),
}

#[derive(Subcommand)]
enum Fuzz {
    /// Record one target's run as a fragment.
    Target(report::fuzz::Target),

    /// Record the property tests' verdicts as a fragment.
    Proptest(report::fuzz::Proptest),

    /// Write the report from the fragments.
    Combine(report::fuzz::Combine),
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
            let opts = collect::Options { sources, out, cache, locals: map, strict, network: !no_network };

            ExitCode::from(collect::run(&opts, None) as u8)
        }
        Cmd::Synthetic { scale, out } => done(synthetic::build(&out, scale as usize).map_err(|e| e.to_string())),
        Cmd::Report(r) => done(match r {
            Report::Size(a) => report::size::main(&a),
            Report::RustCompile(a) => report::compile::main(&a),
            Report::RustCoverage(a) => report::coverage::main(&a),
            Report::RustBench(a) => report::bench::main(&a),
            Report::RustBenchTargets => report::bench::targets(),
            Report::RustBenchRunner => report::bench::runner(),
            Report::Merge(a) => report::merge::main(&a),
            Report::Fuzz(Fuzz::Target(a)) => report::fuzz::target(&a),
            Report::Fuzz(Fuzz::Proptest(a)) => report::fuzz::proptest(&a),
            Report::Fuzz(Fuzz::Combine(a)) => report::fuzz::combine(&a),
        }),
        Cmd::Gate(Gate::Bench(a)) => done(gate::bench::main(&a)),
        Cmd::Publish { reports, branch, readme, merge, dry_run } => {
            done(publish::main(&reports, &branch, readme.as_deref(), merge, dry_run))
        }
    }
}
