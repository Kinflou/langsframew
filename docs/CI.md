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
      - uses: Kinflou/langsframew/.github/actions/build-site@v0.5.0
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

`build-site` takes `sources` (default `sources.yaml`, else `sources.toml`), `output` (default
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
- uses: Kinflou/langsframew/.github/actions/publish-report@v0.5.0
  with:
    reports: typescript.bench.json
```

Reports measured the same way everywhere have actions that write them, each
with its inputs in its `action.yml`:

```yaml
- uses: Kinflou/langsframew/.github/actions/report-size@v0.5.0
  with:
    output: reports/rust.size.json
    toolchain: ${{ steps.rust.outputs.cachekey }}   # optional
    artifacts: |
      ffi/cdylib/x86_64-linux-release=target/release/libexample_ffi.so
      ffi/wasm32-release=target/wasm32-unknown-unknown/release/*.wasm
- uses: Kinflou/langsframew/.github/actions/report-rust-coverage@v0.5.0
  with:
    output: reports/rust.coverage.json
    args: --workspace            # extra cargo-llvm-cov arguments
- uses: Kinflou/langsframew/.github/actions/report-rust-compile@v0.5.0
  with:
    output: reports/rust.compile.json
    args: --workspace --release  # cargo build arguments (a clean build)
    runner: github-hosted        # the machine class; times compare per runner
# Fuzzing: each fuzz job records its target, then one job combines them.
- uses: Kinflou/langsframew/.github/actions/report-fuzz@v0.5.0
  with:
    mode: target
    name: ids_parse
    log: ${{ runner.temp }}/fuzz.log   # libFuzzer's output, -print_final_stats=1
    corpus: core/fuzz/corpus/ids_parse
    artifacts: core/fuzz/artifacts/ids_parse
    toolchain: rustc …
    fragment: ${{ runner.temp }}/stats/ids_parse.json
- uses: Kinflou/langsframew/.github/actions/report-fuzz@v0.5.0   # optional
  with:
    mode: proptest
    log: ${{ runner.temp }}/proptest.log   # cargo test's output
    cases: 100000
    fragment: ${{ runner.temp }}/stats/proptest.json
- uses: Kinflou/langsframew/.github/actions/report-fuzz@v0.5.0
  with:
    mode: combine
    fragments: ${{ runner.temp }}/stats   # the downloaded fragments
    expect: ids_parse ids_compile idp_parse
    output: reports/core.fuzz.json
```

Conformance results (claims reports) have no action: your own runner writes
them from your test suite's results, and `publish-report` publishes them
like any other report. [How a feature gets proven](proving-features.md)
explains what goes in one.

The coverage and compile actions expect the Rust toolchain to be set up
already. Every action runs the `langsframew` binary: the one attached to the
release its tag names, checked against its `.sha256`, on Linux (x86_64, arm64)
and macOS (arm64); elsewhere, or at an unreleased commit, it builds the binary
from source, which needs cargo. `ci` sources need no producer: the collector reads the GitHub API.


### Versions

Releases are `0.x`: any minor release may change the data contract or an
action's inputs, and its release notes say what changed. Pin an exact tag
(`@v0.5.0`) or a commit, and upgrade on purpose; there is no moving `v0` tag.
