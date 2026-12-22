# Design

Status: **draft**

This is the reasoning behind langsframew and the proposals for it. For how
it works today, read [How a feature gets proven](understanding/proving-features.md) and the
[data contract](reference/DATA.md); where this document and those disagree, they
describe what's built.

langsframew shows what a language and its implementations can **prove**,
version by version: which features each implementation supports, how strong
the evidence is, and how performance, size and health move over time. It
began as the [Comline Observatory](https://comlineproject.github.io/observatory/)
and is being made usable by anyone who builds a language.


## Scope

- **It observes; it doesn't run.** Tests, conformance vectors and fuzzers run
  in each implementation's own CI, with whatever tools are native to it
  (`cargo test`, cargo-fuzz, vitest…). They emit reports; langsframew reads
  them. Running every ecosystem's harness would mean rebuilding them all,
  worse.
- **It publishes verdicts; gating is opt-in.** A claim is proven or not, and
  the site says so with its history. Whether a red result blocks a pull
  request or a release stays each repository's decision, in its own CI. A
  repository can let langsframew decide for its benchmarks, by its ledger's
  limits (`langsframew gate bench`); the site never depends on it.
- **The language owns its catalog.** Which features exist, and how strong the
  evidence for each must be, lives in the language's repository (for Comline,
  its specification). langsframew reads it.

Prior art in the same shape: [test262](https://github.com/tc39/test262) with
[test262.fyi](https://test262.fyi) (JavaScript features × engines over time),
and [web-platform-tests](https://github.com/web-platform-tests/wpt) with
[wpt.fyi](https://wpt.fyi). Both are shared, declared tests with many
implementations and published results; neither runs the engines' CI.


## Model

### A language is a graph

langsframew doesn't ask what kind of language it's looking at (compiled,
interpreted, a DSL, self-hosted). It sees **artifacts** joined by **edges**,
and claims are made about artifacts:

```
Comline:      spec ─▶ compiler (Rust) ─▶ generators ─▶ generated code {Rust, TS}
                                                        │ links with
                                                   runtimes {Rust, TS} ─▶ targets {x86_64, thumbv6m, wasm32…}

Lox:          source ─▶ {jlox (Java, tree-walking), clox (C, bytecode)} ─▶ platforms

Self-hosted:  source ─▶ stage0 (foreign) ─▶ stage1 ─▶ stage2 ─▶ stage3
```

What differs between languages is the graph's shape, and therefore which
claims are worth making: a DSL's generators fan out into a product of
languages and targets; a self-hosted compiler has a cycle and a claim of its
own (stage2 and stage3 are byte-identical).

The graph is a way of thinking about which claims to make, not a file
langsframew reads. It becomes data only if the site needs to draw it (see
Open questions).

### Catalog

Owned by the language, at a path its config names:

```yaml
project: lox

ladder:
  - id: behaviour
    levels: [builds, passes, fuzzed]             # weakest first
  - id: target
    levels: [builds, links, runs]

feature:
  - id: closures/upvalue-capture                 # [a-z0-9-/]+, stable
    title: Closures capture upvalues
    description: A closure keeps a variable alive after its scope ends.
    ladder: behaviour
    requires: passes                             # the level that proves it
```

- **A ladder** is a kind of evidence, ordered by strength. The `target`
  ladder is the one in Comline's
  [target tiers](https://github.com/ComlineProject/docs/pull/229) proposal.
- **`requires`** is the level at which a claim about the feature counts as
  proven. It belongs to the language, not to an implementation.
- A catalog may also be JSON, with its features under `features` (as
  Comline's specification's `features.json`).

### Claims, evidence and verdicts

An implementation's CI publishes a report per run, with one entry per subject
and set of axes it checked (so one run can cover several targets):

```json
{
  "format": 1, "commit": "…", "run": "…", "toolchain": "…",
  "subjects": [{
    "name": "clox",
    "axes": { "target": "x86_64-unknown-linux-gnu" },
    "claims": {
      "closures/upvalue-capture": {
        "state": "supported",
        "level": "passes",
        "proven_by": ["test/closures/*.lox"],
        "failing": []
      }
    }
  }]
}
```

- **`state`** is what the implementation **says**: `supported`, `partial`,
  `ignored`, `unsupported` (today's conformance values).
- **`level`** is what its evidence **reached** on the feature's ladder, or
  `null` for none.
- **`axes`** place the claim beyond the subject: a target, a feature set, a
  host version. A claim is the subject, the feature and the axes together:
  `thumbv6m-none-eabi` with no features builds, with `alloc` it doesn't.

The collector derives a **verdict** per claim per version:

| Verdict | When |
|---|---|
| `proven` | `state` is `supported`, and `level` ≥ `requires` (or the feature has no `requires`) |
| `unproven` | `state` is `supported` and `level` < `requires` (claimed, not shown) |
| `partial`, `ignored`, `unsupported` | the `state` |
| `regressed` | was `proven` at an earlier version of the same subject and axes, isn't now, and no one acknowledged the drop |
| `null` | no report mentions it |

A verdict is the state refined by evidence and history, so nothing the state
says is lost: `ignored` (deliberately not done) stays apart from
`unsupported`. Without `requires` the state decides, which is how the Comline
Observatory read every claim before catalogs. Verdicts are computed, never
reported, so a change to `requires` regrades the whole history on the next
run.

A drop that isn't a regression (a claim made too early, then corrected) is
acknowledged in the source's ledger, as the bench ledger accepts a slowdown:
an `[[acknowledged]]` entry names the claim and the pull request or commit
that dropped it, with a reason. The verdict is the state from there on, and
the reason stays on the claim's history.

### Evidence checks

Status: **proposal** ([#24](https://github.com/Kinflou/langsframew/issues/24))

A claim lists its evidence (`proven_by`, `failing`), but nothing checks it:
the implementation picks which tests prove a feature, and its `level` is
taken at its word. Three checks, from the strongest to the lightest.

**Tests named by the catalog.** Where a language has a shared suite (test262,
Crafting Interpreters' tests, conformance vectors), the tests that prove a
feature belong to the language:

```yaml
suite: tests.json                                # in the catalog's repository

feature:
  - id: closures/upvalue-capture
    ladder: behaviour
    requires: passes
    tests: [test/closures/*]                     # ids or globs, expanded against the suite
```

- **A `supported` claim reaches `requires` only when its `proven_by` covers
  every test of the feature, and its `failing` has none of them.** Otherwise
  it's `unproven`, whatever `level` it reports, so an implementation can't
  prove a feature with its easiest tests. `proven_by` ids outside the suite
  don't count.
- **The suite is a JSON array of distinct test ids**, at a path in the
  catalog's repository, read at the same tip. It is machine-produced (a
  script lists the suite's files), so it's JSON; the catalog, written by
  hand, is YAML. Keeping it beside the catalog means the catalog never names
  a repository of the sources file, and the two can't drift apart.
- **Globs expand against the suite.** `*` and `?` stay within a `/`
  segment, `**` crosses them, and an entry without a metacharacter is an
  exact id. Without the suite's list, a glob couldn't tell "all of them
  passed" from "the two it ran passed".
- **Mistakes are errors**, which unpublish the source like any broken
  catalog: `tests` with a glob and no `suite`, an exact id the suite doesn't
  have, a glob that matches nothing, a suite that isn't an array of distinct
  strings. Each of them would otherwise make a feature easier to prove.
- **A feature without `tests`** keeps today's reading. Configuration
  matrices ([#22](https://github.com/Kinflou/langsframew/issues/22)) have no
  shared suite, so their rows are always read that way.
- **Adding a test regrades the history**, since the catalog is read at the
  tip. Versions without the new test become `unproven` too, so a later one
  isn't `regressed`: the bar moved, not the implementation.

**`failing` decides.** A `supported` claim with a non-empty `failing` is
flagged `contradicted`, and its verdict is `unproven`: the claim says one
thing, its evidence another. It is the flag Composition uses when a parent's
claim disagrees with its children's roll-up. `partial` with `failing` is
fine, since that's how `partial` explains itself.

**`weakened`.** Without `tests`, evidence can still shrink unnoticed: delete
a failing test and the claim stays `proven` with less behind it. A `proven`
claim whose `proven_by` lost ids since the subject's previous version is
flagged `weakened`. The verdict stays; the flag says to look. An
acknowledged ledger entry clears it (a rename, a deliberate trim), as it
clears a regression. Features with `tests` aren't checked, since the catalog
decides those.

**Flags in the data.** A claim can carry several flags at once (`overstated`
and `contradicted`, say), so each is a row of its own beside the verdict:
`metric` = the flag's name, value `true` or `null`. The shard says why:
`flags: { "<flag>": [ids] }`, the `failing` ids for `contradicted`, the ids
that left for `weakened`, and `absent`: the feature's tests in neither
`proven_by` nor `failing` (`null` without `tests`). The index keeps a
feature's `tests` as written, not expanded, so a large suite stays out of
the file the site loads first; a cell's required, passed, failing and absent
tests come from its shard.

**Not decided here:**

- **Flaky tests** are the producer's to retry (`report-claims` could retry a
  failing test before reporting it). langsframew observes, and doesn't decide
  what's noise.
- **Several suites per language** wait for a language that needs them: a
  list of `suite`, with test ids prefixed by suite.
- **Tests don't weigh more than others.** A smoke test and a stress test that
  must count differently belong to different features (see Composition).

`suite`, `tests`, `absent` and the flag rows only add, but the `failing` rule
changes how existing data is read: some claims `proven` today become
`unproven` and `contradicted`. That is the point of the rule. The claims
report stays `format` 1; the dataset becomes `format` 3.

### Absence

Status: **proposal** ([#47](https://github.com/Kinflou/langsframew/issues/47))

A `supported` claim can be proven; an `unsupported` or `ignored` one is only
said. Absence is proven the way compilers already test it, with negative
tests (test262's `negative:`, rustc's UI tests, Lox's
`// expect runtime error`): the implementation is given the feature and must
refuse it. The failure to rule out is silent acceptance, a program that runs
and does the wrong thing.

Refusal is a ladder of its own, and a feature names the level at which a
negative claim counts as proven:

```yaml
ladder:
  - id: rejection
    levels: [fails, errors, diagnosed]           # crashes / exits with an error / names the feature

feature:
  - id: classes/inheritance
    ladder: behaviour
    requires: passes
    rejects: diagnosed                           # a level of the rejection ladder
```

A negative claim reports the level its rejection tests reached, in the same
`level` field, read against the rejection ladder:

```json
"classes/inheritance": {
  "state": "unsupported",
  "level": "diagnosed",
  "proven_by": ["test/reject/inheritance.lox"]
}
```

| Verdict | When |
|---|---|
| `excluded` | `state` is `unsupported`, and `level` ≥ `rejects` |
| `declined` | `state` is `ignored`, and `level` ≥ `rejects` |
| `unsupported`, `ignored` | the `state`, without that evidence (as now) |

`excluded` and `declined` stay apart for the same reason `unsupported` and
`ignored` do: not done yet is not the same as not doing it. A feature with no
`rejects` keeps today's reading, since not every absence can be refused (a
missing optimisation has nothing to reject). A drop from `excluded` to
`unsupported` is a regression, as for `proven`.

When a report carries both kinds of evidence, the collector checks one
against the other:

| Flag | When |
|---|---|
| `understated` | `state` is negative, but positive evidence reached `requires` |
| `overstated` | `state` is `supported`, but a rejection test refused it |

Positive and negative evidence in one claim need two fields; which ones is
open (see Open questions).

A catalog feature a subject doesn't mention is flagged `missing` rather than
left empty: once absence can be proven, saying nothing is a gap, not a
quiet `unsupported`. It is the same flag as a declared axis value's
`expects` ([#22](https://github.com/Kinflou/langsframew/issues/22)).

### Composition

Status: **built** ([#14](https://github.com/Kinflou/langsframew/issues/14))

A feature can have parts, so `partial` says which parts are missing instead
of a `note`. A part names its parent; a part the language allows an
implementation to leave out is `optional`:

```yaml
feature:
  - id: classes
    title: Classes
  - id: classes/inheritance
    parent: classes
  - id: classes/static-methods
    parent: classes
    optional: true                               # default false
```

- **A part's id extends its parent's** (`classes/inheritance` under
  `classes`), and the parent is in the catalog. Feature pages already follow
  the id's segments, the check catches a misplaced `parent`, and there's no
  cycle. `parent` stays explicit, since not every prefix is a feature: a
  catalog may use `closures/` only to group rows.
- **Nesting is any depth:** a part can be a parent.
- **A part is no older than its parent** (its `since`): a part can't exist
  before the whole.
- **Whether a part is optional belongs to the language,** like `requires`.

A parent no subject claims is rolled up from its **counted** parts: the
required ones that apply to the version. Optional parts, `n/a` ones and
`premature` claims are shown but don't count.

| Rolled-up verdict | When |
|---|---|
| `proven` | every counted part is `proven` |
| `partial` | some counted parts are `proven`, but not all; the rest are listed |
| `unproven` | none is |

- **Any other verdict counts as not proven:** `unproven`, `regressed`,
  `partial`, `ignored`, `unsupported`, and no claim.
- **A column that claims none of the counted parts** has no roll-up, rather
  than an `unproven` it never claimed.
- **Proven absence adds `excluded`** to the table (every counted part
  `excluded` or `declined`), with
  [#47](https://github.com/Kinflou/langsframew/issues/47).

Which optional parts an implementation offers is an axis, not a
declaration: a build configuration (a feature set, a `no_std` build) is
`axes: { features: "alloc" }`, and a part it leaves out is `unsupported`
under that value. Being optional, it doesn't decide the parent's roll-up
there either.

A subject may also claim a parent directly, with evidence of its own (an
umbrella test, or a claim made before the catalog splits the feature). Its
verdict is then its own claim's, and if that disagrees with its parts'
roll-up on `proven` the cell is flagged `contradicted`, naming the parts that
disagree, rather than one silently winning. `contradicted` already means "the
claim and its evidence disagree" for `failing` tests, and the parts are
evidence too.

A parent that was `proven`, by its own claim or rolled up, and isn't now is
`regressed`, like any claim, and the ledger acknowledges it the same way.
This is what a split looks like: the old id stays as the parent, its
history its own claims up to the split and its roll-up after, and a drop
from `proven` there is `regressed` until the parts catch up, or the ledger
says it was meant.

The site nests parts under their parent, and its rollups count parts, not
parents, so nothing is counted twice.

Composition only adds to catalogs (`parent`, `optional`), so the claims
report stays `format` 1. The dataset gains `parent` and `optional` in
`index.features`, roll-up `verdict` rows and the shard's `parts`; it stays
`format` 5, which no release has yet.

### Catalog versions

Status: **built** ([#25](https://github.com/Kinflou/langsframew/issues/25))

The catalog is read at the tip, which is right for `requires` (raising the
bar regrades the history) but wrong for the features themselves: a feature
added today has no claim at any old version, a project with versions has
implementations claiming against different ones, and a renamed feature
loses its history.

**A project's versions are its releases:** the tags of its `repo`, ordered
by tag date, as cycles are.

```yaml
feature:
  - id: closures/capture
    since: "1.1"                                 # a release, or `unreleased`
    replaces: [closures/upvalue-capture]         # the ids it had before
```

- **`since`** names a release, or `unreleased` for a feature no release has
  yet; anything else is a catalog error. When the release is tagged, the
  catalog names it.
- **A claims report names the version it was checked against:**
  `against: "1.0"`. A feature whose `since` is later is `n/a` for that
  report: a verdict, greyed out, never flagged `missing`, and left out of
  rollups. A claim on such a feature keeps its verdict and is flagged
  `premature`. Reports without `against` read as now.
- **Several versions in one run** use an explicit axis,
  `axes: { against: "1.0" }`, which names the column as any axis does. The
  top-level `against` never enters the column name, so adding it keeps a
  column's history.
- **Moving to an older version isn't a regression:** a `proven` claim that
  is `n/a` now isn't `regressed`.
- **`replaces` lists every id the feature has had** (after `a` → `b` → `c`,
  `c` lists `[b, a]`). Claims and `acknowledged` ledger entries under any of
  them are read as the new id, before verdicts. A subject claiming two of a
  feature's ids in one version is an error.
- **A split** (several features listing one old id) carries no history: the
  old id stays as a **retired** row. With Composition, the old id usually
  stays in the catalog as the parent instead, isn't listed in `replaces`,
  and keeps its history (see Composition).
- **A feature removed with no replacement** is retired: greyed out, after
  the catalog's rows, while any version has a claim on it.
- **`replaces` names only ids not in the catalog**, each once per feature.

### Roles

Status: **built** ([#66](https://github.com/Kinflou/langsframew/issues/66))

A subject answers for the whole catalog, even when part of it was never its
job. Comline's shared core, a C ABI that other runtimes bind to, does the
handshakes, envelopes and framing, and leaves the codecs to its host.

```yaml
role:
  - id: protocol-core
    features: [name-hash, handshake-*, outcome, stream, envelope-*]
```

- **The catalog defines a role; a subject names it.** A "not applicable"
  state on a claim would let an implementation hide its gaps.
- **A feature outside the role is `n/a`** when unclaimed, and flagged
  `out-of-role` when claimed. Inside it, everything reads as without a role.
- **A feature brings its parts**, which it is made of, and its parents, whose
  verdicts come from it.
- **Narrowing a role is a regression** where it drops a proven feature, until
  the ledger acknowledges it: that is the implementation's change. A change to
  what the catalog's role covers isn't one: that is the project's decision,
  and it holds for the whole history, as `requires` does.
- **A role has `replaces`,** as a feature does. The catalog is read at the
  tip, so without it a renamed role would unpublish every report naming it.
- **One role per subject,** named in the report, since one report can hold
  subjects of different kinds. A list, read as the union, can come later.

### Matrices

Today a conformance source names one of two hard-coded matrices (`wire`,
`codegen`). They become declared, with named axes:

```yaml
matrix:
  - id: wire
    title: Wire features × runtimes
    catalog: { repo: specification, path: features.json }
    rows: feature
    columns: subject
  - id: targets
    title: Runtime feature sets × targets
    catalog: { repo: runtime, path: targets.yaml }
    rows: feature
    columns: axes.target
```

A cell shows the verdict, with its evidence level and history on hover. A
source joins a matrix by naming it, as now.

Built so far: a matrix's catalog, now its `project`'s (a catalog in another
repository, such as the runtime's `targets.yaml`, makes that repository a
project of its own). Rows are always features and columns
always subjects with their axes (`clox[target=…]`); `rows` and `columns`
wait until a matrix needs an axis as its columns.

### Telemetry

The existing kinds stay as they are: `bench`, `fuzz`, `size`, `compile`,
`coverage`, `ci`. They aren't language-specific, and versions, release cycles
and comparisons work for them the same way. A fuzz campaign or a
conformance run can also be evidence for a claim, by reporting the `level`
it reached.


## Configuration

`sources.yaml` becomes the project's config. On top of today's `repo` and
`source` lists:

```yaml
site:
  title: Comline Observatory                     # the site's name
  baseline: { source: runtime-bench, name: Rust } # what "ratio to" compares against, or omitted

project:
  - id: comline
    repo: specification
    catalog: features.json

matrix:
  - id: wire
    description: Wire features × runtimes.
    project: comline
```

A project is what the observatory describes, a language or anything else
with features to prove; it holds the catalog, and a matrix names the project
whose features are its rows (see Matrices).

Nothing in the collector or the site names Comline after this.


## Distribution

Through GitHub Actions, as today:

- **`publish-report`** commits a report to the producer's `reports` branch.
- **`report-*`** measure things that are measured the same way everywhere
  (`report-size`, `report-fuzz`, `report-rust-compile`,
  `report-rust-coverage`, `report-rust-bench`). Adapters for other
  ecosystems are added the same way.
- **`gate-rust-bench`** benches a pull request's base and head with Gungraun
  and runs the bench gate on them, for repositories that want it.
- **`build-site`** takes a config file and writes the static site, so a
  consumer needs only a config repository and a Pages workflow.

The collector and the producers are one Rust binary, attached to each
release for Linux (x86_64, arm64) and macOS (arm64), and the site is static,
so `build-site` needs nothing but Node and `git` (and cargo on other
platforms, where the actions build the binary).


## Consumers

- **Comline**: `ComlineProject/observatory` keeps its sources file, its
  title and its Pages deploy, and builds with `build-site`. Its
  `publish-report` and `report-*` actions become shims that forward to
  langsframew's, so no producer repository changes at the same time.
- **Lox** (a test consumer): the
  [Crafting Interpreters](https://github.com/munificent/craftinginterpreters)
  test suite's directories become catalog features, `jlox` and `clox` the
  subjects, and a small runner turns the suite's `// expect:` results into a
  claims report. Lox's graph is unlike Comline's (an interpreter, no code
  generation, two implementations), which is the point: it checks that the
  model isn't Comline's in disguise.


## Migration

1. **Generic in place:** `[project]` config for the title and baseline;
   declared matrices replacing `MATRICES`; Comline's captions moved into its
   config. Comline's site is unchanged after this step.
2. **Catalogs and claims:** the catalog format, the claims report, verdicts.
   The old conformance shapes are still read, and the data contract only
   gains fields, so it stays `format` 1.
3. **`build-site`**, and a first release, `v0.1.0`.
4. **Comline switches over:** `ComlineProject/observatory` builds with
   `build-site`; its actions become shims.
5. **Lox:** a config and a runner, published as an example.


## Open questions

- **Where Lox's config and runner live:** an `examples/` directory here, or a
  repository of their own.
- **Whether the graph becomes data:** a `[[artifact]]` / `[[edge]]` section
  the site draws, or documentation only.
- **Ladders shared between languages:** whether common ones (`target`,
  `behaviour`) ship with langsframew, or every catalog declares its own.
- **Forges other than GitHub:** `ci` reads the GitHub API, and the actions
  are GitHub Actions. The collector itself only needs `git`.
- **The name.**
- **Two kinds of evidence in one claim** (see Absence): a second field
  (`rejection_level`, `rejected_by`), or a claim's `level` read against
  whichever ladder its `state` points at, with the cross-checks fed by a
  separate report.
