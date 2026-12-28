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

# One build at a time. Of those waiting, GitHub keeps the last, which collects
# every report published until then.
concurrency:
  group: site
  cancel-in-progress: false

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
      - uses: Kinflou/langsframew/.github/actions/build-site@v0.20.1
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


### Showing a report once it's published

The site shows the reports there were when it was built. A schedule alone
leaves it behind for hours: GitHub starts scheduled runs when it has room for
them, and skips many. One asked for every 15 minutes ran every four hours or
so, and once only after seven.

So let the publish start the build, and keep the schedule for when that fails
and for `ci` sources, which nothing publishes:

```yaml
- uses: Kinflou/langsframew/.github/actions/publish-report@v0.20.1
  with:
    reports: typescript.bench.json
    site: example/observatory/site.yml
    site-token: ${{ secrets.OBSERVATORY_TOKEN }}
```

`site` is the config repository's workflow, which needs the
`workflow_dispatch` trigger. It is started only when the publish pushed
something. A job's own token can't start a workflow of another repository, so
`site-token` is one you make: a
[fine-grained personal access token](https://github.com/settings/personal-access-tokens/new),
or a GitHub App's, for the config repository alone, with the permission
**Actions: read and write**. It can manage that repository's workflows and
their runs, and can't change its files. Save it as a secret of the organization,
or of each repository that publishes.

A token that is missing or has expired doesn't fail the publish: the step says
so, and the report waits for the site's schedule.


### Producing reports

Producers publish with `publish-report` (`permissions: contents: write`, a
checkout with `fetch-depth: 0`, and never from a pull request: see its
[`action.yml`](https://github.com/Kinflou/langsframew/blob/main/.github/actions/publish-report/action.yml)):

```yaml
- uses: Kinflou/langsframew/.github/actions/publish-report@v0.20.1
  with:
    reports: typescript.bench.json
```

The branch's history is what the site shows, so
[protect it](protecting-reports.md) from being deleted or rewritten.

Reports measured the same way everywhere have actions that write them, each
with its inputs in its `action.yml`:

```yaml
- uses: Kinflou/langsframew/.github/actions/report-size@v0.20.1
  with:
    output: reports/rust.size.json
    toolchain: ${{ steps.rust.outputs.cachekey }}   # optional
    artifacts: |
      ffi/cdylib=target/release/libexample_ffi.so
      # One artifact for several targets, `id@target`: a column each.
      cli@x86_64-linux=dist/x86_64-linux/example
      cli@aarch64-linux=dist/aarch64-linux/example
- uses: Kinflou/langsframew/.github/actions/report-rust-coverage@v0.20.1
  with:
    output: reports/rust.coverage.json
    args: --workspace            # extra cargo-llvm-cov arguments
- uses: Kinflou/langsframew/.github/actions/report-rust-compile@v0.20.1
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

A report measured on many targets needn't wait for all of them: see
[Publishing from several jobs](#publishing-from-several-jobs).

The coverage, compile and bench actions expect the Rust toolchain to be set
up already, and the bench actions valgrind too. Every action runs the
`langsframew` binary: the one attached to the release its tag names, checked
against its `.sha256`, on Linux (x86_64, arm64) and macOS (arm64); elsewhere,
or at an unreleased commit, it builds the binary from source, which needs
cargo. `ci` sources need no producer: the collector reads the GitHub API.


### Publishing from several jobs

When a matrix of jobs measures many targets, decide what may hold back what.
GitHub doesn't always have a runner to spare: a macOS job can wait half an
hour, then fail without having started. If one job `needs` the whole matrix and
publishes everything, that target keeps every other from being published, and
the site goes on showing an older commit, with nothing to say why.

- **Publish apart what may not arrive.** A target on a runner that is often
  busy publishes its own part when it finishes. Claims can be published a
  column at a time, with `merge: true`: a target that wasn't measured keeps its
  last column, which the site marks with its commit. Other reports are
  published whole, so give such a target a report, and a source, of its own.
- **Publish together what arrives together.** Targets on the same kind of
  runner, such as those emulated on x86_64 Linux, can share one publish, and so
  one commit on the `reports` branch. With `if: ${{ !cancelled() }}`, it
  publishes the columns there are, and a target that failed holds back only
  its own.
- **Don't let a waiting run hold back the next.** Runs in one `concurrency`
  group wait for each other, and a job waiting for a runner counts as running.
  Give each target its own group, and keep what waits for a rare runner in a
  workflow apart from the other reports.

Any number of jobs may publish at once. `publish-report` puts its commit on top
of whichever was first, as often as it takes, and skips a result older than the
published one.

A job that `needs` a matrix waits for all of it, so a target that publishes
apart has its two jobs in a workflow of its own, which the matrix calls:

```yaml
name: claims
on:
  push:
    branches: [main]

permissions:
  contents: read

jobs:
  # Each publishes when it finishes.
  native:
    strategy:
      fail-fast: false
      matrix:
        include:
          - { target: aarch64-macos, os: macos-15 }
          - { target: x86_64-windows, os: windows-2025 }
    concurrency:                     # a newer commit replaces a target's run
      group: claims-${{ matrix.target }}
      cancel-in-progress: true
    permissions:
      contents: write
    uses: ./.github/workflows/claims-target.yml   # measures, then publishes with `merge: true`
    with:
      target: ${{ matrix.target }}
      os: ${{ matrix.os }}

  emulated:
    strategy:
      fail-fast: false
      matrix:
        target: [s390x-linux, powerpc-linux, armv5te-linux]
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@v7
      - run: ./tools/claims.sh ${{ matrix.target }} >${{ matrix.target }}.json
      - uses: actions/upload-artifact@v7
        with:
          name: emulated-${{ matrix.target }}
          path: ${{ matrix.target }}.json

  # Those that were measured, in one commit.
  publish:
    needs: emulated
    if: ${{ !cancelled() }}
    runs-on: ubuntu-24.04
    permissions:
      contents: write
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - uses: actions/download-artifact@v8
        with:
          pattern: emulated-*
          path: measured
          merge-multiple: true
      - run: |
          jq -s '.[0] + { subjects: map(.subjects[]) }' measured/*.json >clox.claims.json
      - uses: Kinflou/langsframew/.github/actions/publish-report@v0.20.1
        with:
          reports: clox.claims.json
          merge: true
```


### Versions

Releases are `0.x`: any minor release may change the data contract or an
action's inputs, and its release notes say what changed. Pin an exact tag
(`@v0.20.1`) or a commit, and upgrade on purpose; there is no moving `v0` tag.
