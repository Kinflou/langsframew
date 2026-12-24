# Glossary

These are some of the most relevants words this book uses with a specific meaning, in alphabetical order.


### Acknowledged

A drop in a claim that an implementation has said, in its
[ledger](#ledger), is deliberate: a claim made too early and then corrected.
From the version that made the change, the drop is shown as the claim's
[state](#state) instead of as [regressed](#regressed).

### Axes

Extra facts that place a [claim](#claim) beyond its [subject](#subject):
which target it ran on, which feature set it was built with, which host
version.

**For example**: The language `clox` on `x86_64-unknown-linux-gnu` and `clox` on `wasm32` are
different columns of the [matrix](#matrix)

### Catalog

The [project](#project)'s own list of its [features](#feature), and for each
one how much [evidence](#evidence) proves it ([`requires`](#requires) on a
[ladder](#ladder)). It lives in the project's repository, not in
langsframew, so no implementation can change the bar it's measured against.
It names the project it belongs to, which langsframew checks.
[More](../understanding/proving-features.md) ·
[format](DATA.md#catalogs)

### Claim

One implementation's statement about one [feature](#feature), under one set
of [axes](#axes): its [state](#state), the [level](#level) its evidence
reached, and the tests behind it ([`proven_by`, `failing`](#proven_by)). A
claim is one cell of the [matrix](#matrix) at one [version](#version).

### Claims report

The JSON file an implementation's CI writes with all its [claims](#claim)
for one run, and publishes to its [reports branch](#reports-branch). It's
the [report](#report) of the `conformance` kind.
[Format](DATA.md#conformance)

### Collector

`langsframew collect`: the program that reads every [source's](#source)
history and writes the [dataset](#dataset) the site shows. It reads git
history and the GitHub API; it never runs a test.

### Comparison

Benchmarks declared to measure the same work, sizes of the same artifacts, or
compile times of the same code, in two or more [sources](#source) or in parts of
one: each side's numbers are shown as multiples of one side's, the reference
(for Comline, the TypeScript runtime against the Rust one). Set in
`sources.yaml`; a source no comparison names isn't compared.
[Format](DATA.md#comparisons)

### Config repository

The repository that holds a project's `sources.yaml` and builds and
deploys its site. It needs no code of its own.

### Cycle

The release a [version](#version) leads to: the oldest release tag whose
history contains the measured commit, or `unreleased` when no tag does yet.
Versions are grouped and labelled by cycle (`0.4.0-dev.3`).

### Dataset

What the [collector](#collector) writes and the site reads: a manifest and
content-hashed JSON files, one set per [source](#source). Nothing else
passes between the two. [Format](DATA.md#output-layout)

### Evidence

What a [claim](#claim) rests on: the tests or fuzzing that exercised the
feature, and how far they got, as a [level](#level). The claim names its
tests (`proven_by`), fuzz targets (`fuzzed_by`) and benchmarks
(`benched_by`). langsframew reads the level the implementation's CI reports;
it doesn't check the tests itself, but it does check a level the
[ladder](#ladder) marks `by: fuzz` against the fuzz targets.
[What that guarantees](../understanding/proving-features.md) ·
[format](DATA.md#evidence)

### Feature

One thing a language has, named in its [catalog](#catalog) with a stable id
such as `closures/upvalue-capture`. A row of the [matrix](#matrix). It may
be made of [parts](#part).

### Gate

A check a pull request's CI runs against its base, whose exit status decides
whether it may be merged. langsframew's bench gate holds a pull request to
the [limits](#limit) in the base's benchmark [ledger](#ledger), with the
entries the pull request adds as the costs it accepts. It's optional: the
site doesn't depend on it.

[More](../setting-up/benchmarks.md#gating-pull-requests)

### Ladder

A scale of [evidence](#evidence), weakest first, declared in the
[catalog](#catalog): for example `builds`, `passes`, `fuzzed`. The names
are the language's; langsframew only knows their order, so the language
should write down what each one means. A level written
`{ id: fuzzed, by: fuzz }` is checked: a claim reaches it only when the fuzz
targets it names ran clean, and with `within: <days>`, recently enough.

### Ledger

A file in a repository that records the exceptions its CI let through, each
with the pull request or commit and a reason, like an accounting ledger
records each entry against an account. The collector reads it from the
repository's default branch. There are two kinds:

- **Conformance:** [acknowledged](#acknowledged) drops in claims, so a
  deliberate correction isn't shown as a [regression](#regressed).
- **Benchmark** (`accepted-regressions.yaml`): the [limits](#limit), the
  slowdowns beyond them that were accepted on purpose, and benchmarks removed
  or renamed, so the site can tell an accepted [step](#step) from an
  unexplained one.

[More](../understanding/ledgers.md) · [format](DATA.md#ledgers)

### Level

How far a [claim's](#claim) [evidence](#evidence) got on its feature's
[ladder](#ladder), as reported by the implementation's CI, or none; lowered
to the highest level whose checks pass, for a ladder with checked levels. Compared
with [`requires`](#requires) to decide whether the claim is
[proven](#proven).

### Limit

How far, in percent, a benchmark metric may move from one
[version](#version) to the next before it's a [step](#step). The benchmark
[ledger](#ledger) names one for each gated metric; a metric without one has
no steps. Each version's limits are the ledger's at the commit it measured.

### Matrix

The table that puts every implementation's [claims](#claim) side by side:
[features](#feature) as rows, [subjects](#subject) with their
[axes](#axes) as columns, a [verdict](#verdict) in each cell. It belongs to
one [project](#project), whose catalog gives its rows. Every conformance
[source](#source) that names the same matrix joins its table.

### Part

A [feature](#feature) that names another as its `parent` in the
[catalog](#catalog), with an id that extends the parent's
(`classes/inheritance` under `classes`). A parent no subject claims takes
its [verdict](#verdict) from its required parts: proven when they all are,
partial when some are. An `optional` part is shown under its parent but
doesn't decide it.
[More](../understanding/proving-features.md#features-made-of-parts) ·
[format](DATA.md#composition)

### Producer

A repository's CI job that writes a [report](#report) and publishes it to
the [reports branch](#reports-branch). langsframew's `report-*` actions
are producers; so is a language's own [runner](#runner).

### Project

What the observatory describes: a language, or any other project with
features to prove (a protocol, a file format, an application). Declared in
`sources.yaml` with its own repository and its [catalog](#catalog); its
binaries and libraries are its components.
[More](../understanding/declaring-projects.md) ·
[format](DATA.md#projects)

### Proven

The [verdict](#verdict) of a claim whose [state](#state) is `supported` and
whose [level](#level) is at or above the feature's [`requires`](#requires)
(or the feature has no `requires`). It means the implementation's CI
reported enough evidence, by the language's own bar; it doesn't mean
langsframew checked the tests.
[More](../understanding/proving-features.md)

### `proven_by`

In a [claim](#claim), the tests that back it; `failing` lists the ones that
failed. Shown on the cell so a reader can open them; they don't change the
[verdict](#verdict).

### Regressed

The [verdict](#verdict) of a claim that was [proven](#proven) at an earlier
[version](#version) of the same [source](#source) and isn't now, unless the
drop was [acknowledged](#acknowledged).

### Report

The JSON file a [producer](#producer) writes, of one kind: `bench`, `fuzz`,
`conformance` (a [claims report](#claims-report)), `size`, `compile`,
`coverage`. (`ci` has no report; the collector reads the GitHub API.)
[Formats](DATA.md#kinds)

### Reports branch

A branch, usually `reports`, where a repository's CI commits its
[reports](#report). Every commit that changes a report is one
[version](#version), so the branch's history is the report's history.

### `requires`

In the [catalog](#catalog), the lowest [level](#level) of a feature's
[ladder](#ladder) at which a claim about it counts as [proven](#proven):
the bar. Set by the language, the same for every implementation. Changing
it regrades every version on the next collection.

### Role

A kind of implementation that answers for some of the [features](#feature)
only, such as a core that leaves the codecs to its host. Defined in the
[catalog](#catalog) and named by a [subject](#subject) in its
[claims report](#claims-report); features outside it are `n/a` there.
[More](../understanding/proving-features.md#implementations-of-a-part-of-the-language) ·
[format](DATA.md#roles)

### Runner

What turns an implementation's tests into a
[claims report](#claims-report), in its CI: it maps tests to
[features](#feature) and works out each claim's [level](#level). A script
over the suite's results, or a harness built on the `langsframew-runner`
crate. [Runner](../understanding/runner.md),
[writing one](../setting-up/conformance.md#writing-a-runner)

### Source

One [report's](#report) history, as named in `sources.yaml`: a repository,
a branch and a path, of one kind. A source that can't be read is
[unpublished](#unpublished).

### State

What an implementation *says* about a [feature](#feature) in a
[claim](#claim): `supported`, `partial`, `ignored` (left out on purpose) or
`unsupported` (not done yet). The [verdict](#verdict) refines it with the
[evidence](#evidence).

### Step

On a benchmark, a metric's move of more than its [limit](#limit) between two
consecutive [versions](#version), judged by the earlier version's limits. A
rise is *accepted* when the benchmark [ledger](#ledger) names it, otherwise
*unexplained*.

### Subject

What a [claim](#claim) is about: an implementation, a generator or a
runtime, such as `clox`. With its [axes](#axes), a column of the
[matrix](#matrix).

### Unpublished

A [source](#source) the collector couldn't read (missing path, a report
that doesn't parse, no network for `ci`). The site lists it with the
reason; the rest of the run still succeeds.

### Verdict

What langsframew concludes about a [claim](#claim) at a
[version](#version), from its [state](#state), [level](#level) and
history: `proven`, `unproven`, `regressed`, `partial`, `ignored` or
`unsupported`; or `n/a`, for a feature that doesn't apply to it. Computed by the [collector](#collector), never reported.
[Table](DATA.md#verdicts)

### Version

One published state of a [source](#source): a commit on its
[reports branch](#reports-branch) that changed the report. Labelled within
its [cycle](#cycle) (`unreleased-dev.30`); the last version of a released
cycle also carries the release (`0.4.0`).
