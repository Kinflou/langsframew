# Benchmarks

A `bench` report records one or more numbers per benchmark for a version,
such as instruction counts or wall time. The site charts every benchmark
over versions, compares any two versions, marks the versions where a number
jumped, and compares sources with each other against a
[baseline](../reference/glossary.md#baseline).

There's no action that writes it: benchmark harnesses differ too much. Your
harness, or a short script after it, writes the JSON, and `publish-report`
publishes it. The exact format is in the
[data contract](../reference/DATA.md#bench).


## What to measure

- **Instruction counts** (from Callgrind, through a harness such as
  iai-callgrind) are the same on every run of the same code, on any machine.
  A change of 1% is a real change, so they're the metric to put a limit on
  (see "Steps and the ledger").
- **Wall time** depends on the machine and is noisy between runs. Record it
  with the **runner** it ran on, so times from different machines are never
  in one series, and with its **spread** (how much it varies between runs) so
  the chart can show the noise as a band.


## The report

Each benchmark has an id, and under it one entry per metric. The simplest
form gives each metric a plain number, as instruction counts usually are.


`reports/rust.bench.json`
```json
{
  "commit": "4be1…", "toolchain": "rustc 1.98.0 (…)",
  "metric": "instructions",
  "benches": {
    "rpc/answer": { "ir": 48211 },
    "framing/decode/jsonrpc@1/16": { "ir": 4718 }
  }
}
```

(`ir` is Callgrind's name for instructions; the site shows it as
`instructions`.)

When a metric needs a runner or a spread, give it an object instead
(`benches` in the same file):

```json
"benches": {
  "rpc/answer": {
    "instructions": { "value": 48211 },
    "wall_ns": { "value": 15300, "runner": "github-hosted", "spread": 0.0044 }
  }
}
```

- `runner` makes the metric `wall_ns@github-hosted`: one series per runner.
- `spread` is the run-to-run variation as a fraction of the value (the whole
  width: `0.0044` means ±0.22%).

**Name benchmarks like paths.** The part before the last `/` groups them on
the site. When the last part is a plain number (a payload size, a count), the
benchmarks that differ only in it line up as one family:
`ffi/abi/message/16`, `ffi/abi/message/4096`.

Publish it from the job that runs the benchmarks, and add the source to
`sources.yaml`:

```yaml
- uses: Kinflou/langsframew/.github/actions/publish-report@v0.7.0
  with:
    reports: reports/rust.bench.json
```

```yaml
source:
  - id: runtime-bench
    kind: bench
    title: Rust runtime
    repo: runtime
    branch: reports
    path: rust.bench.json
    ledger: core/benches/accepted-regressions.yaml   # optional, see below
```

**Say where each benchmark is.** A top-level `sources` map gives each
benchmark's file and the lines that are it, and the site links to them at the
commit that was measured:

```json
"sources": { "ffi/abi/message/16": { "path": "benches/abi.rs", "span": [40, 72] } }
```

When file names follow the benchmark names, a `locate` template on the
source does the same without the report: `locate: { path: "benches/{key}.rs" }`.
See the data contract's "Locations".

To compare sources (one implementation's benchmarks against another's), set
the baseline in `project`:
`baseline: { source: runtime-bench, name: Rust }`.


## Steps and the ledger

The repository's ledger names the **limits**: which metrics are gated, and
by how many percent. A **step** is a move of more than a metric's limit from
one version to the next. A metric without a limit has no steps, so a source
whose ledger names no limits shows its charts and nothing more.

Whether a slowdown may be merged is your CI's decision, with the same limits;
langsframew can make it for you (see "Gating pull requests"). Either way, it
shows which steps were expected. If your CI lets a slowdown through on
purpose, add an entry to the ledger in the same pull request:

`core/benches/accepted-regressions.yaml`
```yaml
# $schema: https://kinflou.github.io/langsframew/schema/bench-ledger.json
limits:
  instructions: 1
accepted:
  - pr: 76
    bench: framing/decode/jsonrpc@1/16
    metric: instructions
    max_percent: 1.1
    reason: Validates the header before decoding.
```

The step that pull request caused is then shown as **accepted**, with its
reason; any other rise is **unexplained**.

- **Limit instruction counts,** not wall time on shared runners: its noise
  would mark steps everywhere. A metric is named as the report names it,
  with its runner (`wall_ns@dedicated`), so wall time on a machine of your
  own can have a limit too.
- **There's no default.** A limit is a policy your CI holds to, so the ledger
  says it.
- **A limit change counts from the version after it.** Each version's limits
  are the ledger's at the commit it measured, and a step is judged by the
  version before it: the limits the change was gated by.

[Ledgers](../understanding/ledgers.md) explains the rest: removed and renamed
benchmarks, and how an entry finds its version.


## Gating pull requests

If you want langsframew to decide, `langsframew gate bench` holds each pull
request to the ledger's limits: it compares the head's bench report with the
base's, and its exit status is the verdict. Gating is optional, and the site
reads the ledger the same way with or without it.

Bench the base and the head in the same job, so both run on the same
machine, and write a bench report for each:

```yaml
gate:
  if: github.event_name == 'pull_request'
  runs-on: ubuntu-24.04
  steps:
    - uses: actions/checkout@v7
    - uses: Kinflou/langsframew/.github/actions/setup@v0.7.0
    - name: Bench the base and the head
      env:
        BASE: ${{ github.event.pull_request.base.sha }}
      run: |
        git fetch -q --depth 1 origin "$BASE"
        git worktree add "$RUNNER_TEMP/base" "$BASE"
        (cd "$RUNNER_TEMP/base" && ./bench.sh "$RUNNER_TEMP/base.bench.json")
        ./bench.sh "$RUNNER_TEMP/head.bench.json"
    - name: Gate
      env:
        PR: ${{ github.event.pull_request.number }}
        LEDGER: core/benches/accepted-regressions.yaml
      run: |
        langsframew gate bench --pr "$PR" \
          --base "$RUNNER_TEMP/base.bench.json" --head "$RUNNER_TEMP/head.bench.json" \
          --base-ledger "$RUNNER_TEMP/base/$LEDGER" --ledger "$LEDGER" \
          --markdown "$GITHUB_STEP_SUMMARY"
```

`./bench.sh` stands for your harness and the script after it that writes the
report. Run the gate from a plain `pull_request` trigger, never
`pull_request_target`: it needs only `contents: read`.

Each value of a metric the base's ledger limits is compared with the base's:

| On the head | Verdict |
|---|---|
| A value grew by at most its limit | passes |
| It grew by more, and an `accepted` entry this pull request adds covers it, up to its `max_percent` | passes, listed as accepted |
| It grew by more, with no such entry, or beyond its `max_percent` | fails |
| A benchmark the base had is gone, and a `removed` entry this pull request adds says so | passes, listed |
| It's gone, and no entry says so | fails |
| It was removed with `renamed_to` | its new id is compared with its old values |
| A new benchmark, not a rename | recorded only |
| A metric without a limit | recorded only |

And the ledger's own rules:

- **The limits are the base's.** A pull request can't loosen the gate for
  itself: a limit it changes applies from the next one.
- **Only this pull request's entries count.** Entries already on the base are
  history, and loosen nothing; a new entry's `pr` must be this pull
  request's number.
- **The ledger is append-only.** A pull request that changes or drops an
  entry the base has fails.
- **Every entry must be needed.** An `accepted` entry for a value that didn't
  grow beyond its limit fails, and so does one naming a benchmark or metric
  that isn't there; so does a `removed` entry for a benchmark the head still
  runs, or a rename to an id the base already had.
- **Entries are checked in full:** the keys each table takes, a `reason`, and
  a `max_percent` above the metric's limit.
- **Until the base's ledger names limits, nothing is gated.** The pull request
  that adds them, and may rewrite the ledger as it does, is recorded only; its
  ledger only has to be one the collector reads.

The summary (`--markdown`) gives the verdict, each failure, an `accepted`
entry to paste for each value that grew too much, and every value compared.
Append your own sections to the job summary after it. Under GitHub Actions,
failures, accepted regressions and removals are also annotations on the
ledger's lines, and each failure goes to stderr as well.
