# Continuous Integration (CI)

langsframew runs in GitHub Actions. To collect data about your language, its
implementations, binaries and so on, you add job steps to the workflows of
the repositories that produce it, and one workflow, in a config repository,
that builds and publishes the site.


## GitHub Actions


### Publishing a site

In the config repository, with GitHub Pages set to deploy from Actions:

```yaml
name: site
on:
  push:
    branches: [main]
  schedule:
    - cron: '0 */4 * * *'
  workflow_dispatch:

permissions:
  contents: read

jobs:
  build:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@v7
        with:
          persist-credentials: false
      - uses: actions/cache@v6
        with:
          path: .cache/langsframew-repos
          key: repos-${{ github.run_id }}
          restore-keys: repos-
      - uses: Kinflou/langsframew/.github/actions/build-site@v0.16.0
        with:
          base-path: /${{ github.event.repository.name }}   # empty at a domain's root
      - uses: actions/upload-pages-artifact@v5
        with:
          path: _site

  deploy:
    needs: build
    runs-on: ubuntu-24.04
    permissions:
      pages: write
      id-token: write
    environment:
      name: github-pages
    steps:
      - uses: actions/deploy-pages@v5
```

`build-site` takes `sources` (default `sources.yaml`), `output` (default
`_site`), `base-path`, `cache` and `token`; see its
[`action.yml`](https://github.com/Kinflou/langsframew/blob/main/.github/actions/build-site/action.yml).

`setup` puts the `langsframew` binary on PATH, to run it yourself. For
example, a frequent schedule can collect with `--no-network` and
`SOURCE_DATE_EPOCH=0`, and build only when the manifest's hash differs from
the last deployed one (every data file's content reaches it); the Comline
Observatory's `site.yml` does this.


### Producing reports

Producers publish with `publish-report` (`permissions: contents: write`, a
checkout with `fetch-depth: 0`, and never from a pull request: see its
[`action.yml`](https://github.com/Kinflou/langsframew/blob/main/.github/actions/publish-report/action.yml)):

```yaml
- uses: Kinflou/langsframew/.github/actions/publish-report@v0.16.0
  with:
    reports: typescript.bench.json
```

Reports measured the same way everywhere have actions that write them, each
with its inputs in its `action.yml`:

```yaml
- uses: Kinflou/langsframew/.github/actions/report-size@v0.16.0
  with:
    output: reports/rust.size.json
    toolchain: ${{ steps.rust.outputs.cachekey }}   # optional
    artifacts: |
      ffi/cdylib=target/release/libexample_ffi.so
      # One artifact for several targets, `id@target`: a column each.
      cli@x86_64-linux=dist/x86_64-linux/example
      cli@aarch64-linux=dist/aarch64-linux/example
- uses: Kinflou/langsframew/.github/actions/report-rust-coverage@v0.16.0
  with:
    output: reports/rust.coverage.json
    args: --workspace            # extra cargo-llvm-cov arguments
- uses: Kinflou/langsframew/.github/actions/report-rust-compile@v0.16.0
  with:
    output: reports/rust.compile.json
    args: --workspace --release  # cargo build arguments (a clean build)
    runner: github-hosted        # the machine class; times compare per runner
```

A size report covers every target at once: build each in its own job, then hand
the files to one that reports them. Benchmarks are counted on a machine per
target, and `merge-reports` makes one report of them (see
[Benchmarks](benchmarks.md), "Several targets").

[Conformance tests](conformance.md) (claims reports, written by your own
runner), [Fuzzing](fuzzing.md) (`report-fuzz`, a job per target and one that
combines them) and [Benchmarks](benchmarks.md) (`report-rust-bench` for
Gungraun and Criterion, or your own harness; gated, if you want, by
`gate-rust-bench` or `langsframew gate bench`) each have a page of their
own.

The coverage, compile and bench actions expect the Rust toolchain to be set
up already, and the bench actions valgrind too. Every action runs the
`langsframew` binary: the one attached to the release its tag names, checked
against its `.sha256`, on Linux (x86_64, arm64) and macOS (arm64); elsewhere,
or at an unreleased commit, it builds the binary from source, which needs
cargo. `ci` sources need no producer: the collector reads the GitHub API.


### Versions

Releases are `0.x`: any minor release may change the data contract or an
action's inputs, and its release notes say what changed. Pin an exact tag
(`@v0.16.0`) or a commit, and upgrade on purpose; there is no moving `v0` tag.
