# Fuzzing

A `fuzz` report records, for every fuzz target, how long it ran, how many
inputs it tried, how big its corpus grew and whether it found anything. It
can also carry the verdicts of property tests. The site charts each of these
per version, so you see a campaign grow, and the version where a finding
appeared.

The `report-fuzz` action writes the report from cargo-fuzz (libFuzzer) logs.
Its exact format is in the [data contract](../reference/DATA.md#fuzz).


## How the report is put together

Fuzz targets usually run in parallel, one job each, so the report is built
in two steps:

1. **Each fuzz job** runs its target and then `report-fuzz` with
   `mode: target`, which reads the log and writes a small **fragment** for
   that target. A property-test job can do the same with `mode: proptest`.
2. **One report job**, after all of them, downloads the fragments and runs
   `report-fuzz` with `mode: combine`, which writes the report. Then
   `publish-report` publishes it.

From each target's run, the fragment records:

| Value | Where it comes from |
|---|---|
| `executions` | the inputs libFuzzer ran (its final stats; in fork mode, the parent's last status line) |
| `seconds` | libFuzzer's run time, or the step's wall time (`wall-seconds`) when it stopped on a finding and printed none |
| `corpus` | the number of files in the corpus directory after the run |
| `findings` | the files libFuzzer saved in the artifacts directory (`crash-`, `leak-`, `timeout-`, `oom-`, `slow-unit-`) |

A target whose log has no stats (it didn't build or start), or one named in
`expect` that left no fragment, gets an `error` and no numbers, so the chart
shows a gap rather than a misleading zero.

From property tests (`mode: proptest`), each `test NAME ... ok` or
`... FAILED` line of the test harness's output becomes a pass or fail, and
`cases` records how many cases each test ran.


## A workflow

```yaml
name: fuzz
on:
  schedule:
    - cron: '0 3 * * *'
  workflow_dispatch:

permissions:
  contents: read

jobs:
  fuzz:
    runs-on: ubuntu-24.04
    strategy:
      fail-fast: false               # one target's finding doesn't stop the rest
      matrix:
        target: [ids_parse, ids_compile, idp_parse]
    steps:
      - uses: actions/checkout@v7
        with:
          persist-credentials: false
      - run: rustup toolchain install nightly && cargo install cargo-fuzz --locked
      - id: rust
        run: echo "version=$(rustc +nightly --version)" >>"$GITHUB_OUTPUT"
      - name: Fuzz
        working-directory: core
        continue-on-error: true      # a finding is recorded, not a failed workflow
        run: |
          cargo +nightly fuzz run ${{ matrix.target }} -- \
            -max_total_time=600 -print_final_stats=1 2>&1 | tee "$RUNNER_TEMP/fuzz.log"
      - uses: Kinflou/langsframew/.github/actions/report-fuzz@v0.12.0
        with:
          mode: target
          name: ${{ matrix.target }}
          log: ${{ runner.temp }}/fuzz.log
          corpus: core/fuzz/corpus/${{ matrix.target }}
          artifacts: core/fuzz/artifacts/${{ matrix.target }}
          toolchain: ${{ steps.rust.outputs.version }}
          fragment: ${{ runner.temp }}/stats/${{ matrix.target }}.json
      - uses: actions/upload-artifact@v7
        with:
          name: fuzz-stats-${{ matrix.target }}
          path: ${{ runner.temp }}/stats

  report:
    needs: fuzz
    if: always()                     # report even when a target failed
    runs-on: ubuntu-24.04
    permissions:
      contents: write                # publish-report commits to `reports`
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - uses: actions/download-artifact@v8
        with:
          pattern: fuzz-stats-*
          path: ${{ runner.temp }}/stats
      - uses: Kinflou/langsframew/.github/actions/report-fuzz@v0.12.0
        with:
          mode: combine
          fragments: ${{ runner.temp }}/stats
          expect: ids_parse ids_compile idp_parse
          output: reports/core.fuzz.json
      - uses: Kinflou/langsframew/.github/actions/publish-report@v0.12.0
        with:
          reports: reports/core.fuzz.json
```

Property tests fit in as one more job: run them with the case count you
want, keep the output, and write a fragment the report job picks up with the
rest:

```yaml
      - run: PROPTEST_CASES=100000 cargo test --release 2>&1 | tee "$RUNNER_TEMP/proptest.log"
      - uses: Kinflou/langsframew/.github/actions/report-fuzz@v0.12.0
        with:
          mode: proptest
          log: ${{ runner.temp }}/proptest.log
          cases: 100000
          fragment: ${{ runner.temp }}/stats/proptest.json
```

Then add the source to `sources.yaml` in the config repository:

```yaml
source:
  - id: core-fuzz
    kind: fuzz
    title: Core fuzzing
    repo: core
    branch: reports
    path: core.fuzz.json
```

The site links each target and property to its file at the commit that was
fuzzed. `report-fuzz` writes them into the report's `sources`:

- **A target:** the one file git tracks at cargo-fuzz's
  `**/fuzz_targets/<target>.rs`. If your layout is different, use the
  `source` input.
- **A property:** the one line in git's `.rs` files that declares
  `fn <name>`, where `<name>` is the last segment of the test's name.

A target with no such file, or a property whose name is declared more than
once, gets no link. A report written another way can say where its keys are
in `sources` (see "Locations" in the data contract).


## Reading it on the site

- More `executions` and a larger `corpus` are better; any `findings` are
  bad. The source's card says "no findings, all properties pass", or how
  many findings and failing properties there are.
- Compare runs of the same length: a ten-minute run and an hour's run can't
  be told apart by `executions` alone, so keep `-max_total_time` fixed, or
  read `executions` against `seconds`.
- A fuzz campaign can also be [evidence](../reference/glossary.md#evidence)
  for a feature: a language whose ladder has a `fuzzed` level lets a runner
  report it once the feature's targets ran clean. See
  [How a feature gets proven](../understanding/proving-features.md).
