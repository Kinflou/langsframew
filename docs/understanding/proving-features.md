# How a feature gets proven

This is the plain-language walkthrough: you have a language, one or more
implementations, and their test suites. How does a cell in the conformance
matrix end up saying **proven**, and what does that word actually guarantee?

The exact field-by-field format is in the [data contract](../reference/DATA.md)
("conformance", "Catalogs", "Verdicts", "Ledgers"). This page explains how the
pieces fit; it doesn't repeat every rule.


## The short version

1. **The language** writes down its features and, for each one, how much
   evidence counts as proof. That list is the **catalog**.
2. **Each implementation's CI** runs its own tests, works out which features
   they exercise and how far they got, and writes a **claims report**.
3. **langsframew** reads the catalog and every claims report ever published,
   and compares them: a claim whose evidence reached the bar the catalog sets
   is **proven**. It does this for every version, so you also see when a
   feature became proven and when it stopped being.

The collector never runs a test. The judgement of whether a test passed is
made in the implementation's CI (with the
[`langsframew-runner`](runner.md) crate, or your own script); the
collector's job is to hold that judgement against the language's bar, and to
keep the history.


## Who decides what

| Question | Decided by | Written in |
| --- | --- | --- |
| Which features does the language have? | the language | the catalog |
| What kinds of evidence exist, and which is stronger? | the language | the catalog's ladders |
| How much evidence proves a given feature? | the language | the feature's `requires` |
| Which tests exercise a feature? | the implementation | its runner (the script that writes the report) |
| Did those tests pass, and how far did the evidence get? | the implementation's CI | the claims report's `level` |
| Which fuzz targets and benchmarks exercise a feature? | the implementation | the claims report's `fuzzed_by` and `benched_by` |
| Did those fuzz targets run clean? | langsframew, from the fuzz source | computed, for a level the ladder checks |
| Does the implementation say it supports the feature? | the implementation | the claims report's `state` |
| Is the claim proven? | langsframew, from the two above | computed; never reported |

The split matters: an implementation can't lower the bar for itself, because
the bar is in the language's repository, and the language can't mark an
implementation as passing, because the results come from that
implementation's CI.


## A worked example

A small language, Lox, has two implementations: `jlox` (Java) and `clox` (C).
Its test suite is a directory of programs, each with the output it must
produce:

```sh
test/closures/close_over_later_variable.lox
test/closures/nested_closure.lox
test/classes/inherit_methods.lox
…
```

### 1. The language writes a catalog

`lox/features.yaml`
```yaml
# $schema: https://kinflou.github.io/langsframew/schema/catalog.json
project: lox                    # the project declared in sources.yaml

ladder:
  - id: behaviour
    levels: [builds, passes, { id: fuzzed, by: fuzz }]     # weakest first

feature:
  - id: closures/upvalue-capture
    title: Closures capture upvalues
    description: A closure keeps a variable alive after its scope ends.
    ladder: behaviour
    requires: passes
  - id: classes/inheritance
    title: Classes inherit methods
    ladder: behaviour
    requires: passes
```

A **ladder** is a scale of evidence, weakest first. The level names are the
language's own; langsframew only knows their order. Here the language means:

- `builds`: the implementation compiles with the feature's code in it;
- `passes`: every test for the feature produces the expected output;
- `fuzzed`: on top of that, a fuzzer exercised it and found nothing.

`by: fuzz` makes `fuzzed` a **checked** level: langsframew doesn't take the
runner's word for it, but looks the claim's fuzz targets up itself (step 3).

What each level means is the language's definition, so write it down next to
the catalog. Every runner has to apply the same definition, or the levels
mean different things in different columns.

**`requires`** is the bar: the lowest level at which a claim about this
feature counts as proven. A feature without `requires` is proven by the
implementation saying `supported`, with no evidence needed.

### 2. Each implementation's CI writes a claims report

`clox`'s CI runs the suite as usual. A runner then groups the results by
feature (here, a test directory maps to a feature) and writes:

`clox.claims.json`
```json
{
  "$schema": "https://kinflou.github.io/langsframew/schema/claims.json",
  "format": 1,
  "run": "https://github.com/…/runs/1234", "commit": "4be1…",
  "subjects": [{
    "name": "clox",
    "claims": {
      "closures/upvalue-capture": {
        "state": "supported",
        "level": "fuzzed",
        "proven_by": ["test/closures/close_over_later_variable.lox",
                      "test/closures/nested_closure.lox"],
        "failing": [],
        "fuzzed_by": ["upvalues"],
        "benched_by": ["closures/capture/256"]
      },
      "classes/inheritance": {
        "state": "partial",
        "level": "builds",
        "proven_by": ["test/classes/inherit_methods.lox"],
        "failing": ["test/classes/inherit_methods.lox"]
      }
    }
  }]
}
```

Each claim answers two separate questions:

- **`state`**: what the implementation *says*: `supported`, `partial`,
  `ignored` (deliberately left out) or `unsupported` (not done yet).
- **`level`**: how far its *evidence* got on the ladder. The runner works
  this out: all of the feature's tests passed, so `passes`; some failed but
  the build succeeded, so only `builds`.

`proven_by` and `failing` name the tests behind the claim. The site shows
them on the cell, so a reader can open the tests behind any verdict. A
`supported` claim with `failing` tests is never `proven`: it's flagged
`contradicted`, since the claim says one thing and its evidence another.

`fuzzed_by` and `benched_by` name the rest of the evidence: the fuzz targets
that exercise the feature and the benchmarks that measure what it costs, as
keys of `clox`'s fuzz and bench sources. The sources file links them
(`evidence: { fuzz: clox-fuzz, bench: clox-bench }` on the conformance
source). Benchmarks don't prove anything; the feature's page shows them
beside the claim.

The CI publishes the file to its `reports` branch with `publish-report` (see
[Conformance tests](../setting-up/conformance.md)). Every commit that changes
it is one version.

### 3. langsframew computes the verdict

First, a checked level is checked. `closures/upvalue-capture` reports
`fuzzed`, so langsframew reads the `upvalues` target in `clox-fuzz`, at its
newest version on or before this one: if it ran and found nothing, the level
stands; if it's missing, didn't run or has findings, the level drops to
`passes`, and the cell says which target and why. A claim at a checked level
that names no targets drops too.

Then, for each claim, at each version:

| clox claim | state | level | requires | verdict |
| --- | --- | --- | --- | --- |
| closures/upvalue-capture | supported | fuzzed (checked) | passes | **proven** |
| classes/inheritance | supported | builds | passes | **unproven**: claimed, not shown |

The full table, including `partial`, `ignored` and `unsupported`, is in the
data contract's "Verdicts".

### 4. History: regressions

Suppose a later `clox` commit breaks closures, and its report now says
`level: builds`. That claim was proven at an earlier version and isn't now,
so its verdict becomes **regressed**, not just `unproven`. The site marks it
in the cell's history with the version that dropped it.

Sometimes a drop is deliberate: a claim was made too early and has been
corrected. The implementation then **acknowledges** it in its ledger, a file
in its own repository, with the pull request (or commit) that made the
change and the reason:

`clox/conformance/acknowledged.yaml`

``` yaml
# $schema: https://kinflou.github.io/langsframew/schema/conformance-ledger.json
acknowledged:
  - subject: clox
    feature: closures/upvalue-capture
    pr: 214
    reason: Claimed before upvalues were closed on return; reverted until fixed.
```

From that version on, the verdict is the plain state again, and the reason
shows on the claim's history. [Ledgers](ledgers.md) covers how an entry
finds its version, and what happens if the claim drops again later.

### 5. The matrix

Every claims report that names the same matrix lands in one table: features
as rows, implementations (with their axes, such as a target) as columns.
`jlox` publishes its own report from its own repository and appears as a
second column. Each cell shows the verdict; opening it shows the state, the
level, the tests in `proven_by` and `failing`, and the history.


## What "proven" guarantees, and what it doesn't

**It guarantees** that, at that version, the implementation's own CI reported
evidence at or above the level the language requires, for the commit it
names, and that the report and its run are linked so anyone can check them.
It also guarantees the bar wasn't set by the implementation.

A checked level guarantees more: the fuzz targets the claim names ran, at
the newest fuzz run on or before it, and found nothing.

**It doesn't guarantee** that the tests are good tests. For unchecked levels
langsframew trusts the report: it doesn't run the tests or look at
`proven_by`, beyond checking that `failing` is empty. If a runner leaves a
failing test out of the report, the cell says proven. Nor does a checked level say the
fuzz targets are good ones, only that the ones named ran clean. The defences are outside langsframew:

- **Shared tests.** When every implementation runs the language's own suite
  (as with test262 or Lox's `test/`), a feature's tests are the same in every
  column, and a weak test is everyone's problem, fixed once.
- **A shared runner, or a written definition of each level,** so `passes`
  means the same thing in every column.
- **Traceability.** Every cell links to the CI run and lists the tests, so a
  doubtful verdict can be checked by reading them.


## Choosing `requires`

- Start where the tests are: `passes` for behaviour that has tests.
- Raise it for features where tests aren't enough evidence (parsers and
  decoders are good candidates for `fuzzed`).
- Give a checked level a `within` (`{ id: fuzzed, by: fuzz, within: 30 }`)
  when old fuzzing shouldn't count: a claim then needs a fuzz run no more
  than that many days before it, or its level drops as `stale`.
- Leave it out only where saying "supported" is all there is.

`requires` is read from the tip of the language's default branch, so changing
it regrades the whole history on the next collection. Raising a bar turns
past `proven` cells into `unproven`; that's intended, since the history then
shows which versions would meet today's standard.


## Features made of parts

A feature can be made of parts, so a column that supports some of them says
which, rather than `partial` and a note:

```yaml
feature:
  - id: classes
    title: Classes
  - id: classes/inheritance
    parent: classes
  - id: classes/static-methods
    parent: classes
    optional: true                        # an implementation may leave it out
```

- **A part's id extends its parent's**, and its `parent` names it. Parts can
  have parts of their own.
- **A column that doesn't claim the parent** gets its verdict from the
  required parts: `proven` when every one is, `partial` when some are,
  `unproven` when none is. The cell lists the parts that aren't proven.
  Optional parts, and parts newer than the version a report was checked
  against, don't count.
- **A column that claims the parent** (an umbrella test, or a claim from
  before the catalog split the feature) keeps its own verdict. If its parts
  say otherwise, the cell is flagged `contradicted`.
- **A parent that was proven and isn't now** is `regressed`, like any claim.
  When a feature is split into parts, its old id stays in the catalog as the
  parent and keeps its history; if its parts aren't all proven yet, add an
  `acknowledged` ledger entry for the drop.

The matrix nests parts under their parent, and its counts take the parts,
not the parent. Which optional parts a build offers is an axis
(`axes: { features: alloc }`): a part a build leaves out is `unsupported`
there, and doesn't decide its parent.


## Implementations of a part of the language

Some implementations answer for only part of the features, by design: a
protocol core that leaves the codecs to whatever embeds it, a parser without
an evaluator. Calling the rest `unsupported` makes a finished core look
unfinished, and leaving it out looks like an oversight. The catalog names
each kind of implementation as a **role**:

```yaml
role:
  - id: core
    title: Protocol core
    features: [handshake, envelope-*]     # ids or globs; a feature brings its parts
```

and a subject says which one it fills:

```json
{ "name": "c-abi", "role": "core", "claims": { … } }
```

- **Features outside the role are `n/a`** for that column, greyed out and
  left out of its counts. One it claims anyway is flagged `out-of-role`.
- **Features inside it read as usual**, so a gap still shows as one.
- **The language decides what a role covers.** An implementation can't call a
  feature "not applicable" on its own.
- **Taking a role doesn't hide a drop.** A feature the column had proven, and
  stops claiming because its new role leaves it out, is `regressed` until an
  `acknowledged` ledger entry says the change is deliberate.
- **Renaming a role** takes `replaces: [<old id>]`, since old reports still
  name it.


## When the catalog changes

Raising `requires` should regrade old versions. Adding, renaming or removing
a feature shouldn't, since old claims were made against an older catalog.
The catalog says which features changed, and how:

```yaml
feature:
  - id: closures/capture
    since: "1.1"                          # the release that added it, or `unreleased`
    replaces: [closures/upvalue-capture]  # every id it had before
```

- **`since`** pairs with the claims report's `against` (the release its
  cases came from). A feature added after it is `n/a` for that report,
  greyed out rather than counted as a gap; claimed anyway, it's flagged
  `premature`. A report without `against` is checked against every feature.
- **`replaces`** carries a rename's history: claims, regressions and
  acknowledged ledger entries under the old id read as the new one. When
  several features list the same old id (a split), none of them inherits
  it; keep the old id as their parent instead (see above).
- **A feature removed from the catalog** stays as a greyed-out row, after
  the others, while any version has a claim on it. Rollups leave it out.

The [data contract](../reference/DATA.md) has the rules ("Catalog versions",
"Roles" and "Renames").
