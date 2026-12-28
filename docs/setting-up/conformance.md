# Conformance tests

A claims report records, for every feature of a language, what an
implementation says about it (`state`), how far its tests got (`level`) and
which tests those were. The site holds each claim against the bar the
language's catalog sets, and shows the verdict as one column of the
conformance matrix, with its history per version.

There's no action that writes it: only you know your test format. A
[runner](../understanding/runner.md) writes the JSON, either a short script
after your tests or a harness built on the `langsframew-runner` crate, and
`publish-report` publishes it. The exact format is in the
[data contract](../reference/DATA.md#conformance);
[How a feature gets proven](../understanding/proving-features.md) explains
catalogs, ladders and verdicts.


## Writing a runner

A runner is usually a short script in the implementation's CI, after the
tests run, that:

1. maps each test to a feature (by directory, by a tag in the test file, or by
   a table you keep);
2. for each feature, sets `level` to the highest ladder level whose condition
   held, and lists the tests in `proven_by` and the failures in `failing`;
3. sets `state` from what the implementation declares: a feature it doesn't
   implement is `unsupported` or `ignored`, not `supported` with no level;
4. writes the claims report with the run's `commit` and `run` URL.

Keep the mapping from tests to features in the language's repository when
you can, so every implementation's runner uses the same one. Write down what
each level means next to the catalog, too: `passes` has to mean the same
thing in every column.

### With `langsframew-runner`

When the suite is a corpus of cases the runner puts to the implementation
(see [Runner](../understanding/runner.md#the-harness)), the crate does steps
2 to 4 but the level:

```toml
[dev-dependencies]
langsframew-runner = { git = "https://github.com/Kinflou/langsframew", tag = "v0.20.1" }
```

Implement `Case` for your cases, and `Request` and `Reply` for their
questions and answers to drive a process through `Lines` (or
`Implementation`, to call a library in process). Then:

```rust
use langsframew_runner::claims::{self, Claim, State, Subject};
use langsframew_runner::{locations, run_all, Lines};

let mut clox = Lines::new(child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
let outcomes = run_all(&cases, &mut clox)?;

let mut subject = Subject { name: "clox".into(), ..Default::default() };
for (feature, ids) in &features {        // feature id → its case ids
    let mut claim = Claim::tested(ids, &outcomes);
    if claim.state != State::Unsupported {
        claim.level = Some(if claim.failing.is_empty() { "passes" } else { "builds" }.into());
    }
    subject.claims.insert(feature.clone(), claim);
}
let report = claims::report(Some(&commit), Some(&run), None, Some("1.1"), &[subject], &locations(&cases));
std::fs::write("clox.claims.json", serde_json::to_string_pretty(&report)?)?;
```

`Claim::tested` sets `state` from the outcomes (`unsupported` when every case
was not implemented, `partial` when some were or some failed, `supported`
when every case passed), and `proven_by` and `failing`
from the cases that ran. A feature the implementation deliberately leaves
out is `Claim::new(State::Ignored)`. `fuzzed_by` and `benched_by` are the
caller's to fill, like `level`. A case whose `Case::location` says where its
file is (a path, and the lines that are the case) gets a link on the site:
`locations` gathers them into the report's `sources`. `against` is the
release of the language the cases come from (`Some("1.1")`, or
`Some("unreleased")` for its tip): features added after it are `n/a` rather
than missing (see the [data contract](../reference/DATA.md), "Catalog
versions"); `None` checks every feature. A report committed to the repository it
measures, written by a test rather than in CI, passes no `commit`: the
collector reads it as measuring the commit that changed it.


## The report

`clox.claims.json`
```json
{
  "$schema": "https://kinflou.github.io/langsframew/schema/claims.json",
  "format": 1, "commit": "4be1…", "run": "https://github.com/…/runs/1234",
  "toolchain": "gcc 15.2.1",
  "subjects": [{
    "name": "clox",
    "claims": {
      "closures/upvalue-capture": {
        "state": "supported",
        "level": "passes",
        "proven_by": ["test/closures/close_over_later_variable.lox",
                      "test/closures/nested_closure.lox"],
        "failing": []
      },
      "classes/inheritance": {
        "state": "partial",
        "level": "builds",
        "proven_by": ["test/classes/inherit_methods.lox"],
        "failing": ["test/classes/inherit_methods.lox"],
        "note": "Single inheritance only.",
        "tracking": "https://github.com/…/issues/88"
      },
      "strings/interning": {
        "state": "supported",
        "level": "fuzzed",
        "proven_by": ["test/strings/intern.lox"],
        "fuzzed_by": ["string_table"],
        "benched_by": ["strings/intern/1024"]
      }
    }
  }]
}
```

- `commit` is required: `publish-report` refuses a report without it, and
  skips one older than the report already published.
- `note` and `tracking` (an issue or pull request) show on the cell.
- A top-level `sources` map can say where each test is, `{ "path", "span"?,
  "repo"?, "commit"? }` by test id; or the source's `locate` template can,
  when test ids are paths (`locate: { repo: lox, path: "{key}" }` for a shared
  suite in the language's repository). The site links each test to its file
  at the commit that ran; see the data contract's "Locations".
- `fuzzed_by` names the fuzz targets (or `proptest/<property>`) that exercise
  the feature, and `benched_by` the benchmarks that measure it, as keys of the
  implementation's fuzz and bench sources (see below).
- A feature the report leaves out has no claim, and no verdict, at that
  version; the catalog still lists it as a row.

**One subject per column.** When one build runs on several targets or
configurations, give each its own subject with `axes`; each becomes its own
column, `clox[target=x86_64-unknown-linux-gnu]`:

```json
"subjects": [
  { "name": "clox", "axes": { "target": "x86_64-unknown-linux-gnu" }, "claims": { … } },
  { "name": "clox", "axes": { "target": "wasm32-wasip2" }, "claims": { … } }
]
```

Neither a name nor an axis value may contain `/`.

**When some targets take longer**, let each job publish its own column as it
finishes: a report with that one subject, and `merge: true` on
`publish-report`. The other columns stay as they were, and the site marks one
that is still from an earlier commit. See
[Publishing from several jobs](CI.md#publishing-from-several-jobs) for which
targets to publish apart and which together, and the data contract's
[Columns published apart](../reference/DATA.md#columns-published-apart).

**A subject that answers for part of the language only** names its role,
`"role": "core"` (`Subject`'s `role`, with the crate), when the catalog
defines one: features outside it are `n/a` rather than missing. See
[Implementations of a part of the language](../understanding/proving-features.md#implementations-of-a-part-of-the-language).


## A workflow

Run it on every push to the default branch, not on pull requests: every
commit that changes the published report is one version.

```yaml
name: conformance
on:
  push:
    branches: [main]
  workflow_dispatch:

permissions:
  contents: write                    # publish-report commits to `reports`

jobs:
  conformance:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - name: Test
        continue-on-error: true      # a failing test is a claim's level, not a failed workflow
        run: make test 2>&1 | tee "$RUNNER_TEMP/test.log"
      - name: Write the claims report
        env:
          RUN: ${{ github.server_url }}/${{ github.repository }}/actions/runs/${{ github.run_id }}
        run: ./tools/claims.py --log "$RUNNER_TEMP/test.log" --commit "$GITHUB_SHA" --run "$RUN" >clox.claims.json
      - uses: Kinflou/langsframew/.github/actions/publish-report@v0.20.1
        with:
          reports: clox.claims.json
```

Then, in the config repository's `sources.yaml`, declare the project and its
matrix once, and add a source for each implementation's report:

```yaml
project:
  - id: lox
    title: Lox
    repo: lox                               # the language's repository
    catalog: features.yaml                  # its catalog, which says `project: lox`

matrix:
  - id: lox
    description: Lox features × implementations.
    project: lox

source:
  - id: lox-clox
    kind: conformance
    matrix: lox
    title: clox
    repo: clox
    branch: reports
    path: clox.claims.json
    ledger: conformance/acknowledged.yaml   # optional, see below
    # optional: where `fuzzed_by` and `benched_by` keys are
    evidence: { fuzz: clox-fuzz, bench: clox-bench }
```

Every source with the same `matrix` lands in one table, so another
implementation, in its own repository, joins it with one more source.


## Reading it on the site

- A claim whose level reached the feature's `requires` is **proven**; one
  that says `supported` but falls short is **unproven**. The full table is
  in the data contract's "Verdicts".
- A claim that was proven and no longer is becomes **regressed**, marked at
  the version that dropped it. When the drop is deliberate, acknowledge it in
  the implementation's ledger in the same pull request;
  [Ledgers](../understanding/ledgers.md) explains how.
- Opening a cell shows the state, level, note, tracking link, the tests in
  `proven_by` and `failing`, and the CI run, so any verdict can be checked.
- A fuzz campaign can raise a claim further. When the language's ladder
  checks its `fuzzed` level (`{ id: fuzzed, by: fuzz }`), a claim reaches it
  only if the [fuzz targets](fuzzing.md) in its `fuzzed_by` ran clean in the
  source its `evidence.fuzz` names; otherwise its level is lowered, and the
  cell says why.
- Each source has its own page (`/implementation/<source>/`): its columns
  alone, one per target when its subjects have a `target` axis, and the
  features whose verdict isn't the same in all of them. The matrix's column
  headings and the source's card lead to it.
- `/implementation/` lists the sources by matrix. Below each matrix's are the
  [comparisons](benchmarks.md) between them: those of two sources or more,
  each a source of a component that is on the matrix.
- A column is shown at the versions whose report lists it, so a subject that
  gains an axis (`clox`, then `clox[target=…]`) leaves its old column in the
  history only.
- Each feature has its own page (`/conformance/<matrix>/<feature>/`): every
  column's claim, the fuzz targets and benchmarks they name with their values,
  and the history.
