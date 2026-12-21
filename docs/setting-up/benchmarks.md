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
  A change of 1% is a real change, so they're what the site marks steps on.
- **Wall time** depends on the machine and is noisy between runs. Record it
  with the **runner** it ran on, so times from different machines are never
  in one series, and with its **spread** (how much it varies between runs) so
  the chart can show the noise as a band.


## The report

Each benchmark has an id, and under it one entry per metric. The simplest
form gives each metric a plain number, as instruction counts usually are.


```json
// reports/rust.bench.json 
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
- uses: Kinflou/langsframew/.github/actions/publish-report@v0.6.0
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

A **step** is an instruction count that moved more than 1% from one version
to the next. Wall time isn't checked: its noise would mark steps everywhere.

langsframew doesn't stop a slowdown from being merged; your CI decides that.
What it does is show which steps were expected. If your CI lets a slowdown
through on purpose, add an entry to the repository's ledger in the same
pull request:

```yaml
# core/benches/accepted-regressions.yaml
# yaml-language-server: $schema=https://raw.githubusercontent.com/Kinflou/langsframew/main/schema/inputs/bench-ledger.schema.json
accepted:
  - pr: 76
    bench: framing/decode/jsonrpc@1/16
    max_percent: 1.1
    reason: Validates the header before decoding.
```

The step that pull request caused is then shown as **accepted**, with its
reason; any other rise is **unexplained**. [Ledgers](../understanding/ledgers.md)
explains the rest: removed and renamed benchmarks, and how an entry finds
its version.
