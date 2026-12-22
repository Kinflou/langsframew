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

langsframew doesn't stop a slowdown from being merged; your CI decides that,
with the same limits. What langsframew does is show which steps were
expected. If your CI lets a slowdown through on purpose, add an entry to the
ledger in the same pull request:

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
