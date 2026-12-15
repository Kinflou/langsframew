# langsframew

What a language and its implementations can **prove**, version by version:
which features each implementation supports and how strong the evidence is,
next to benchmarks, fuzzing, size, compile times, coverage and CI. Every
published version can be opened, and any two (or more) compared.

It began as the [Comline Observatory](https://comlineproject.github.io/observatory/),
which still uses it. Design and scope: [`docs/design.md`](docs/design.md).

It observes and doesn't gate: tests, conformance runs and fuzzers run in each
repository's own CI, and blocking a pull request stays that CI's decision.

## How it fits together

- **A config repository** holds a [`sources.toml`](sources.toml) (format:
  [`DATA.md`](DATA.md)): the project's title, its repositories, every report
  to read, and the conformance matrices with their catalogs.
- **Producers** are the language's repositories' CI. Each commits a JSON report
  to its own `reports` branch; every commit that changes a report is one
  version. Conformance results are claims reports: what each implementation
  says it supports, and how far its evidence got on the feature's ladder
  (DATA.md "conformance", "Catalogs", "Verdicts").
- **`collector/`** (Python standard library) walks those histories and writes
  the dataset; **`site/`** (SvelteKit, static) renders it.

## Publishing a site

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
      - uses: Kinflou/langsframew/.github/actions/build-site@v0.2.0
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

`build-site` takes `sources` (default `sources.toml`), `output` (default
`_site`), `base-path`, `cache` and `token`; see its
[`action.yml`](.github/actions/build-site/action.yml).

## Versions

Releases are `0.x`: any minor release may change the data contract or an
action's inputs, and its release notes say what changed. Pin an exact tag
(`@v0.2.0`) or a commit, and upgrade on purpose; there is no moving `v0` tag.

## Producing reports

Producers publish with `publish-report` (`permissions: contents: write`, a
checkout with `fetch-depth: 0`, and never from a pull request: see its
[`action.yml`](.github/actions/publish-report/action.yml)):

```yaml
- uses: Kinflou/langsframew/.github/actions/publish-report@v0.2.0
  with:
    reports: typescript.bench.json
```

Reports measured the same way everywhere have actions that write them, each
with its inputs in its `action.yml`:

```yaml
- uses: Kinflou/langsframew/.github/actions/report-size@v0.2.0
  with:
    output: reports/rust.size.json
    toolchain: ${{ steps.rust.outputs.cachekey }}   # optional
    artifacts: |
      ffi/cdylib/x86_64-linux-release=target/release/libexample_ffi.so
      ffi/wasm32-release=target/wasm32-unknown-unknown/release/*.wasm
- uses: Kinflou/langsframew/.github/actions/report-rust-coverage@v0.2.0
  with:
    output: reports/rust.coverage.json
    args: --workspace            # extra cargo-llvm-cov arguments
- uses: Kinflou/langsframew/.github/actions/report-rust-compile@v0.2.0
  with:
    output: reports/rust.compile.json
    args: --workspace --release  # cargo build arguments (a clean build)
    runner: github-hosted        # the machine class; times compare per runner
# Fuzzing: each fuzz job records its target, then one job combines them.
- uses: Kinflou/langsframew/.github/actions/report-fuzz@v0.2.0
  with:
    mode: target
    name: ids_parse
    log: ${{ runner.temp }}/fuzz.log   # libFuzzer's output, -print_final_stats=1
    corpus: core/fuzz/corpus/ids_parse
    artifacts: core/fuzz/artifacts/ids_parse
    toolchain: rustc …
    fragment: ${{ runner.temp }}/stats/ids_parse.json
- uses: Kinflou/langsframew/.github/actions/report-fuzz@v0.2.0   # optional
  with:
    mode: proptest
    log: ${{ runner.temp }}/proptest.log   # cargo test's output
    cases: 100000
    fragment: ${{ runner.temp }}/stats/proptest.json
- uses: Kinflou/langsframew/.github/actions/report-fuzz@v0.2.0
  with:
    mode: combine
    fragments: ${{ runner.temp }}/stats   # the downloaded fragments
    expect: ids_parse ids_compile idp_parse
    output: reports/core.fuzz.json
```

The coverage and compile actions expect the Rust toolchain to be set up
already. `ci` sources need no producer: the collector reads the GitHub API.

## Running locally

The `sources.toml` here observes langsframew itself (its CI runs); point
`--sources` at any other config, and `--local name=path` at checkouts you
already have.

```sh
python3 collector/collect.py --sources sources.toml --out site/static/data
cd site && npm ci && npm run dev
```

`collector/synthetic.py --scale N --out site/static/data` writes a synthetic
dataset instead, as the site's performance budget tests use.
