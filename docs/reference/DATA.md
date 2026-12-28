# Data contract

The collector (`langsframew collect`) writes this; the site (`site/`) reads
it. Nothing else is shared between them. Change both sides in one pull
request, and bump `format` when the shape changes.


## Inputs: `sources.yaml`

```yaml
# $schema: https://kinflou.github.io/langsframew/schema/sources.json
site:
  title: Example Observatory                    # the site's name; default "Observatory"

project:                                        # optional; see "Projects"
  - id: example                                 # [a-z0-9-]+, unique
    title: Example protocol                     # default: the id
    description: A wire protocol.               # optional
    repo: specification                         # a declared repo: the project's own
    # Its catalog (see "Catalogs"), a path in `repo`, read at the default
    # branch's tip, for every conformance source that names no `features` of
    # its own. Optional.
    catalog: features.json

matrix:
  - id: wire                                    # [a-z0-9-]+, unique; conformance sources name it
    description: Wire features × runtimes.      # shown under the matrix's heading; optional
    project: example                            # a declared project: its features are the rows

repo:
  - name: runtime                               # used in source ids and links
    url: https://github.com/example/runtime
    default_branch: main
    # A release tag: the named group `version` is the release's version.
    tag: '^v(?P<version>\d+\.\d+\.\d+(?:[-+].*)?)$'
  - name: specification                         # holds the catalog
    url: https://github.com/example/specification
    default_branch: main
    tag: '^v(?P<version>\d+\.\d+\.\d+)$'

source:
  - id: runtime-bench                           # [a-z0-9-]+, unique
    kind: bench                                 # bench | fuzz | conformance | size | compile | coverage | ci
    title: Rust runtime
    repo: runtime
    branch: reports
    path: rust.bench.json
    # bench and conformance, optional: the ledger, read from the repo's default
    # branch (its tip): accepted regressions (bench) or acknowledged ones
    # (conformance); see "Ledgers". A bench ledger's limits are read at each
    # version's commit (see "Steps")
    ledger: runtime/core/benches/accepted-regressions.yaml
    # optional: where a key's file is, when its name says (see "Locations");
    # `{key}` is the key, `repo` defaults to the source's
    locate: { path: "benches/{key}.rs" }

  - id: typescript-bench
    kind: bench
    title: TypeScript runtime
    repo: runtime
    branch: reports
    path: typescript.bench.json

  - id: runtime-fuzz
    kind: fuzz
    title: Rust runtime
    repo: runtime
    branch: reports
    path: rust.fuzz.json

  - id: wire-rust
    kind: conformance
    matrix: wire                                # conformance only: a declared matrix
    title: Rust runtime
    repo: runtime
    branch: main
    path: runtime/conformance/reports/rust.json
    # conformance only, optional: this source's catalog instead of its project's,
    # a path in the matrix's project's repo (the default branch's tip)
    features: generators/rust/features.json
    # conformance only, optional: the sources its claims' `fuzzed_by` and
    # `benched_by` keys are in (a declared source of that kind); see "Evidence"
    evidence: { fuzz: runtime-fuzz, bench: runtime-bench }
    # conformance: `{key}` is a test id in `proven_by` or `failing`
    locate: { repo: specification, path: "tests/{key}" }

component:                                      # optional; see "Components"
  - id: runtime                                 # [a-z0-9-]+, unique
    title: Rust runtime                         # default: the id
    type: library                               # library | binary
    description: The runtime crate.             # optional
    project: example                            # optional: a declared project it is part of
    match:                                      # source id → patterns over its keys
      runtime-bench: ['rpc/**', 'framing/**']
      wire-rust: [rust]                         # conformance: the subjects' names

comparison:                                     # optional; see "Comparisons"
  - id: runtimes                                # [a-z0-9-]+, unique: its page's address
    title: Runtimes
    note: TypeScript is counted after JIT warm-up. # optional: shown on its page
    against: { source: runtime-bench, name: Rust } # the reference, a bench source
    sources:                                    # each is compared with the reference
      - source: typescript-bench
        name: TypeScript                        # default: the source's title
        metric: instructions-opt                # default: instructions
      - { source: typescript-bench, name: TypeScript no-opt }
  - id: c-abi                                   # within one source
    title: Shared core
    against: { source: runtime-bench, name: Direct, keys: ffi/core/** } # default: every key
    sources:
      - { source: runtime-bench, name: C ABI, keys: ffi/abi/** }
```

**YAML.** The sources file, ledgers and catalogs are YAML, or JSON, which
YAML reads too. `--sources` defaults to `sources.yaml`. Keys are strings,
values untagged and finite; a key twice is an error, and `<<` merges apply.
A file ending `.toml` is an error: a sources file's stops the run, a
catalog's or ledger's is read as one that doesn't parse.

**Schema.** `schema/inputs/` has CUE definitions for these files:
`#Sources`, `#Catalog` (`#CatalogJSON` for `.json`), `#BenchLedger` and
`#ConformanceLedger`; `schema/reports/` has them for the reports CI writes,
so far `#Claims` (see "`conformance`"). Check one with
`cue vet -c -d '#Sources' ./schema/inputs sources.yaml`. They reject keys the
collector would ignore, but can't check across files (a catalog's project,
a suite's ids); the collector has the last word.

Each has a JSON Schema beside it, generated from the CUE (`schema/generate.sh`),
for editors, served with the book as `schema/<name>.json`
(`schema/inputs/sources.schema.json` as `schema/sources.json`). Name it in
the file: a line
`# $schema: https://kinflou.github.io/langsframew/schema/sources.json`
in YAML (yaml-language-server reads it from 1.24; older versions want
`# yaml-language-server: $schema=…`), a `"$schema"` key in JSON. The JSON
Schemas check each entry's shape, not names between entries (an unknown repo,
a duplicate id); CUE does both.

A source's **branch** is walked first-parent, oldest first; each commit that
changed `path` is one **version**.

### Projects

A project is what the rest describes: a language, a protocol, a file format,
an application. It has its own repository, and it may own a catalog: which
features it has and how much evidence proves each. Its implementations,
binaries and libraries are its components.

Every matrix belongs to one project, and its rows are that project's
features. A conformance source reads its matrix's project's catalog, or the
catalog its `features` names, which must be in the same repository. Either
way the catalog states the project it belongs to (see "Catalogs"), so a source
pointed at another project's catalog is unpublished, not judged against the
wrong features. A component may name the project it is part of.

A site with no matrix needs no project. A `project` that's a table, not a
list, is a bad sources file: the site's title is under `site`.

### Comparisons

A comparison says which benchmarks measure the same work, which sizes are of the
same artifact, or which compile times are of the same code, so that dividing one's numbers by another's means something.
Nothing is compared unless it is declared here: publishing benchmarks doesn't
make a source comparable.

It has two or more sides: `against`, the reference, and each of `sources`. A
side is a bench, size or compile source, the `metric` read from it (default:
`instructions`, `bytes` of a size source, or `seconds@github-hosted` of a
compile source), and a `name` for what it is there ("Rust", "C ABI"). The sides
are all of one kind. Its ratio is its number over the reference's, per
benchmark, artifact or crate.

A comparison is one page with every side on it; a reader can pick another side
as the reference there. Each kind has an area of its own, which lists its
comparisons at `/ratio/<kind>/` and has their pages at `/ratio/<kind>/<id>/`:
"Benchmark ratios" (`bench`), "Size ratios" (`size`) and "Compile ratios"
(`compile`). `/ratio/` has all three.

Compile times are compared by the whole build, `total`, with the crates below
it: a mean over crates would count a small one as much as a large one. Compare
one workspace built two ways, such as with and without a feature, each way a
source with a report of its own. Two workspaces only say which has more code.
Build both ways in one job: hosted machines differ by more than most changes do.

The sides are matched by key: the same work has the same key in every source.
A side's `keys` narrows it to some of its source's benchmarks, and says which
part of their names is the work: a pattern whose wildcards stand for it, the
rest literal. `*` is within a `/` segment, at most one to each; `**` is one or
more whole segments, at most once. So

- `ffi/abi/**` against `ffi/core/**` divides `ffi/abi/feed/16` by
  `ffi/core/feed/16`, as `feed/16`;
- `envelope/*/jsonrpc@1/*` against `envelope/*/comline.call@1/*` divides
  `envelope/encode/jsonrpc@1/16` by `envelope/encode/comline.call@1/16`, as
  `encode/16`.

This is how a source is compared with itself: one route through the code
against another, or an option against none (`observers/*/events` against
`observers/*/none`). Sides of one source are always at the same version.

One target against another needs no `keys`: a report has the same key for each
(see "Targets"), so the sides differ in their `metric`, such as
`bytes@wasm32` against `bytes@x86_64-linux`.

There can be any number of comparisons, and a source can be in several. Ids
are distinct, and so are the names within a comparison; no two of its sides
have the same source, `keys` and `metric`. Every side must be a declared bench,
size or compile source; anything else is a bad sources file. A side stays on the site when it
is unpublished or has no benchmark in common with the reference, and says so.
The collector warns when a side's source is published but has nothing of its
`metric` and `keys` at the newest version.


## Versions

| Field | Meaning |
|---|---|
| `id` | the commit that published the version (on the source's branch), full hex |
| `commit` | the commit that was **measured**: the report's `commit` field when it has one, otherwise `id` |
| `date` | `id`'s committer date, ISO 8601 UTC (`2026-11-07T10:18:12Z`) |
| `cycle` | the release the version leads to: the version string of the **oldest** tag (by the tag commit's committer date) whose history contains `commit`; `"unreleased"` when no tag contains it, or when `commit` isn't in the repository |
| `label` | `<cycle>-dev.<n>`, or `unreleased-dev.<n>`; `n` counts from 1 within the cycle, in version order |
| `release` | on the **last** version of a released cycle only: that release's version string; otherwise `null` |
| `run` | the report's `run` URL, or `null` |
| `toolchain` | the report's `toolchain`, or `null` |

Versions are ordered by `date`, ties by walk order. A commit on the walk
that deleted `path` is not a version. If `commit` isn't in the repository it
stays as reported and the collector warns on stderr. A cycle's `date` is the
tag commit's committer date (not the tag object's). Labels are recomputed
from scratch on every run, so a new tag regroups older versions on its own.


## Locations

Where a key's file is: a benchmark, a fuzz target or property, an artifact, a
test a claim names. Links point into the file **at the commit that was
measured**, so they never go stale.

Every report kind may carry a top-level `sources` map (`ci` has no report):

```json
"sources": {
  "rpc/answer/16": { "path": "benches/rpc.rs", "span": [80, 112] },
  "closures/upvalue": { "repo": "specification", "commit": "9f2c…", "path": "tests/closures.lox", "span": [14, 31] }
}
```

The key is a row's `key` (a bench id, a fuzz target, `proptest/<property>`, an
artifact, a crate, a unit), or for a conformance report a test id from
`proven_by` or `failing`. `path` is required; `span` is optional, `[first,
last]` lines, 1-based and inclusive: the part of the file that is the key,
whatever it is (a function, a table's entry, a corpus case). `repo`, a declared
repo, defaults to the source's.

A source's `locate` gives the rest, for keys the report's `sources` doesn't
name: `{ path, repo? }`, `path` with `{key}` replaced by the key.

Each location is resolved to a commit:

- `commit` when the report gives one (a commit of that repo);
- otherwise the version's measured `commit`, when the repo is the source's;
- otherwise the repo's default branch tip at collection time, and the
  location is **unpinned**: it may not be the file that ran.

A location whose `path` doesn't exist at that commit is dropped (a warning
when the report named it; silently when `locate` made it up). A `span` that
isn't two lines with `1 ≤ first ≤ last ≤` the file's length is dropped with
a warning; the path stays.

The shard of every version (`ci` aside) carries them:
`"locations": { "<key>": { "path", "span", "commit", "pinned", "url" } }`,
`span` `null` when absent, `pinned` `false` for an unpinned one, `url` the
file on the repo's host (`<repo url>/blob/<commit>/<path>`, then `#L<first>`
or `#L<first>-L<last>`). `{}` when there are none. A report's `sources` is
never carried into the shard otherwise.


## Output layout

```
<out>/
  manifest.json                       # never hashed; the only fixed name
  sources/summary.<hash>.json
  sources/component-<id>.<hash>.json  # one per component
  sources/<id>/index.<hash>.json
  sources/<id>/releases.<hash>.json
  sources/<id>/cycle-<cycle>.<hash>.json
  sources/<id>/steps.<hash>.json      # bench, when its ledger names limits
  sources/<id>/v/<version id>.<hash>.json
```

`<hash>` is the first 12 hex digits of the SHA-256 of the file's bytes. All
JSON is written minified with sorted keys, so an unchanged input gives
byte-identical output and the same names. Paths inside files are relative to
`<out>`.


### `manifest.json`

```json
{
  "format": 12,
  "generated": "2026-11-08T12:00:00Z",
  "run": "https://github.com/example/observatory/actions/runs/1234567890",
  "reports": [ { "repo": "runtime", "url": "https://github.com/example/runtime",
                 "commit": "3f2a…", "published": "2026-11-08T11:52:10Z" } ],
  "summary": "sources/summary.9c41….json",
  "site": { "title": "Example Observatory" },
  "comparisons": [ { "id": "runtimes", "kind": "bench", "title": "Runtimes",
                     "note": "TypeScript is counted after JIT warm-up.",
                     "against": { "source": "runtime-bench", "name": "Rust", "metric": "instructions", "keys": null },
                     "sources": [ { "source": "typescript-bench", "name": "TypeScript", "metric": "instructions-opt",
                                    "keys": null } ] } ],
  "projects": [ { "id": "example", "title": "Example protocol", "description": "A wire protocol.",
                  "repo": "specification" } ],
  "matrices": [ { "id": "wire", "description": "Wire features × runtimes.", "project": "example" } ],
  "components": [ { "id": "runtime", "title": "Rust runtime", "type": "library",
                    "description": "The runtime crate.", "project": "example",
                    "sources": ["runtime-bench", "wire-rust"],
                    "members": "sources/component-runtime.5b0e….json" } ],
  "sources": [
    { "id": "runtime-bench", "kind": "bench", "title": "Rust runtime",
      "repo": "runtime", "matrix": null,
      "status": "ok", "index": "sources/runtime-bench/index.3f2a….json" },
    { "id": "wire-typescript", "kind": "conformance", "title": "TypeScript runtime",
      "repo": "typescript-runtime", "matrix": "wire",
      "status": "unpublished", "reason": "path not found on branch main" }
  ]
}
```

`site`, `projects` and `matrices` are `site`, `project` and `matrix` as
configured, with the defaults filled in (a missing `description` is `null`; a project's `catalog` is left out). The site reads them at build time, and uses the
defaults only when there is no dataset.

`generated`, `run` and `reports` say when the dataset was written and from what;
the site's header shows them. `run` is the GitHub Actions run that wrote it,
`null` elsewhere. `reports` has the newest report of each repository, the newest
first: the `commit` it measured, and when it was `published` to the reports
branch. Repositories declared with the same `url` are one, by the name its first
source has. `ci` sources read runs, so a repository with nothing else isn't in it.

A source that fails for any reason (unreachable, no versions, a report that
doesn't parse) is `"unpublished"` with a `reason`; the run still succeeds. The
collector exits non-zero only on a bad sources file or `--strict`.

`comparisons` is one entry per declared comparison, in the sources file's order
(`[]` when none), with the defaults filled in, a missing `note` or `keys`
`null`, and the `kind` of its sources: `bench`, `size` or `compile`.

`components` is one entry per declared component, in the sources file's
order (`[]` when none); see "Components".

`summary` is the path of the summary file (below); the site reads it, and
only it, for the overview and the `/<kind>/` index pages.


### `summary.<hash>.json`

What each source's card shows, so those pages don't load any source's chunks.
One entry per `ok` source (unpublished ones have none), keyed by source id:

```json
{ "sources": { "runtime-bench": {
    "label": "unreleased-dev.30", "date": "2026-11-07T10:18:12Z", "release": null,
    "spark": [1.4, 1.38, 1.2, 1.0], "sparkLabel": "geometric mean, relative to the newest version",
    "badge": { "text": "no findings, all properties pass", "cls": "s-pass" } } },
  "ratios": { "runtimes": [ { "ratio": 1.66, "keys": 1038, "better": "lower" } ] } }
```

- `label`, `date`, `release`: the latest version's (the last in `versions`).

- `spark`: the series over the **newest cycle**, one value per version, with
  `null` for a gap; when it has more than 40 points it is reduced to 40 by
  LTTB over its non-null points. Per kind, and `sparkLabel` says which:
  bench = geometric mean of each metric relative to its value at the newest
  version; fuzz = total `executions`; size = total `bytes`; compile = the
  `total` row; coverage = `total`/`lines`; ci = pass rate over the last 10
  runs (percent); conformance = number of `proven` cells (see "Verdicts").

- `badge`: the status line, `{ "text", "cls" }` (`cls` is a swatch class, or
  `""` for none), computed at the latest version; `null` for bench, or when
  the row it needs is missing.

`ratios` has an entry per declared comparison (see "Comparisons"), keyed by its
`id`: a list with one element per side in its `sources`, in their order. `ratio`
is the geometric mean, over the `keys` benchmarks the side has in common with
the reference, of the side's metric divided by the reference's, each at its
latest version; of compile times, it is the ratio of `total` alone when both
have it. `better` is the metric's (see "Which way is better"). A side is
`null` when it has none in common, or when it or the reference is unpublished.


### Components

A component is a binary or a library, the project it is part of if any, and
which rows of the sources are its.
It doesn't change any source's files: the site shows a page per component that
collects its rows from every source.

A component's `match` maps a source id to glob patterns. A pattern is matched
against each row's `key`, or for a conformance source against each subject's
name (the column without its axes, so `clox` matches
`clox[target=x86_64-unknown-linux-gnu]` and every other target). `*`, `?` and
`[…]` stay within one `/`-separated segment, and `**` as a whole segment
matches any number of them (`rpc/**`; `**` alone takes the whole source). A row
may belong to more than one component. A bad pattern, or a source id that isn't
declared, is a bad sources file. A pattern that matches nothing in a published
source is a warning.

`component-<id>.<hash>.json` holds the matched keys of each published source,
sorted, each key once (whatever its metrics); a source with none, or an
unpublished one, is left out:

```json
{ "sources": { "runtime-bench": ["framing/decode/16", "rpc/answer"],
               "wire-rust": ["rust/envelope", "rust/handshake"] } }
```

In the manifest's entry, `sources` lists the source ids in that file, in the
sources file's order, and `members` is the file's path.


### `index.<hash>.json`

```json
{
  "id": "runtime-bench", "kind": "bench", "title": "Rust runtime",
  "repo": "runtime", "repo_url": "https://github.com/example/runtime",
  "branch": "reports", "path": "rust.bench.json", "matrix": null,
  "versions": [ { "id": "…", "commit": "…", "date": "…", "cycle": "unreleased",
                  "label": "unreleased-dev.1", "release": null,
                  "run": null, "toolchain": "rustc 1.98.0 (…)",
                  "shard": "sources/runtime-bench/v/<id>.<hash>.json" } ],
  "cycles": [ { "id": "0.1.0", "tag": "v0.1.0", "date": "…", "chunk": "sources/…/cycle-0.1.0.<hash>.json" },
              { "id": "unreleased", "tag": null, "date": null, "chunk": "…" } ],
  "releases": "sources/runtime-bench/releases.<hash>.json",
  "metrics": [ { "key": "rpc/answer", "metric": "instructions",
                 "unit": "instructions", "type": "number", "target": null,
                 "group": "rpc", "param": null, "better": "lower" } ],
  "features": null,
  "ledger": [ { "kind": "accepted", "pr": 76, "bench": "framing/decode/jsonrpc@1/16",
                "metric": "instructions", "max_percent": 1.1, "renamed_to": null,
                "reason": "…", "version": 12 } ],
  "steps": "sources/runtime-bench/steps.<hash>.json"
}
```

- `cycles` are in release order (tag date), `unreleased` last; only cycles
  with at least one version are listed.

- `metrics` is the union over all versions, sorted by `key` then `metric`. A
  chunk's `values[i]` belongs to `metrics[i]`.

- `group` is `key` up to its last `/` (`null` when there's none); `param` is the
  last segment when it is a plain integer, written as a JSON number
  (`ffi/abi/…/message/4096` → group `ffi/abi/…/message`, param `4096`), so
  payload-size families line up; `null` otherwise.

- `better` is `"higher"`, `"lower"` or `null`: which direction is an improvement
  (see "Which way is better"). `null` for `verdict` and `state` rows,
  and for a number that is neither.

- `target` is what the value was built for, when it is reported per target (see
  "Targets"); `null` otherwise.

- `unit` is `null` for `verdict` and `state` rows. Fuzz units: `executions`,
  `inputs` (corpus), `findings`, `s` (seconds), `cases`. A format-2 bench
  metric's unit is its metric name.

- `features` (conformance only): `{ "<feature id>": { "title", "description",
  "requires", "levels", "checks", "tests", "since", "replaces", "retired" } }` from the source's catalog (see
  "Catalogs"); `levels` is the feature's ladder, weakest first; `checks` maps
  each of its levels that has a `by` to it and its `within`
  (`{ "fuzzed": { "by": "fuzz", "within": 30 } }`, `within` `null` when
  absent; `{}` when no level has a `by`); `requires`, `levels` and `checks` are `null` when it has no
  ladder; `tests`, `since` and `replaces` are as written, `null` when absent; `retired` is
  `false` for the catalog's features and `true` for a claimed id that isn't one (see "Renames").
  `null` for other kinds.

- `roles` (conformance only): `{ "<role id>": { "title", "description",
  "features", "replaces" } }` from the source's catalog, `features` the sorted
  ids the role answers for, its globs, parts and parents expanded (see
  "Roles"); `{}` when it has none. `null` for other kinds.

- `evidence` (conformance only): the sources file's `evidence`, as
  `{ "fuzz": "<source id>" | null, "bench": "<source id>" | null }` (both
  `null` when it has none). `null` for other kinds.

- `ledger` (bench and conformance): the source's ledger entries, `null` when
  the sources file names none (see "Ledgers").

- `steps` (bench): the path of the source's steps file, `null` when no
  version's ledger names `limits`, and for other kinds (see "Steps").


### Chunks: `cycle-<cycle>.<hash>.json` and `releases.<hash>.json`

Columnar, aligned to a list of version indexes into `index.versions`:

```json
{ "versions": [0, 1, 2, 5],
  "values": [ [4718, 4718, null, 4720], … ] }
```

`values[i][j]` is `metrics[i]` at version `versions[j]`, or `null` when that
version doesn't have it.

Bench only, and only when some metric of the source reports a `spread` in any
version: `"spread": [ null, [0.0044, null, 0.008, 0.005], … ]`, aligned like
`values`. `spread[i]` is `null` for a metric that never has one (in any
version of the source); otherwise `spread[i][j]` is the spread at that
version, or `null` where it's absent. Without any spread the key is left out.
The site draws `value × (1 ± spread / 2)` as a band and shows `±spread/2` in
the compare table. A cycle chunk holds that cycle's versions; the
releases chunk holds the one `release` version of each released cycle (empty
`versions` when there's no tag yet).


### Shards: `v/<version id>.<hash>.json`

The version's report, normalised per kind (below), with its `locations`
(see "Locations") and nothing else. Loaded only when one version is opened
or two are compared in detail.


## Kinds


### Targets

A `bench` or `size` report may say what a number was built for, so that one
report, at one commit, has the same benchmark or artifact for several targets.
The numbers go under `targets`, by the target's name, in a bench metric or in an
artifact:

```json
{ "benches": { "rpc/answer": { "instructions": { "targets": {
    "x86_64-linux": { "value": 4718 }, "wasm32": { "value": 6102, "spread": 0.0044 } } } } } }
```

- **Each is a metric of its own,** `<metric>@<target>` (`instructions@wasm32`,
  `bytes@wasm32`), under the one key, with the target in the index's `target`.
  A ledger's `limits` and a comparison's `metric` name it so. The site has a
  table with a column per target, after one for the number without a target.
- **A number without a target** may stand beside them, under the metric's own
  name.
- **A name** isn't empty and has no `/` or `@`. A bench metric has a `runner` or
  `targets`, not both. A report that breaks either rule doesn't parse.
- **Don't put the target in the key.** Keys are what the same work is matched by.
- **Measured on a machine each,** the targets' reports become one with
  `langsframew report merge` (the `merge-reports` action). They have the same
  `commit` and `toolchain`, and don't disagree on a number.


### `bench`

Input (format 1, today's `rust.bench.json`):
`{ runtime, commit, toolchain, metric: "instructions", benches: { "<id>": { "ir": N } } }`.

- Metric rows: `key` = bench id, `metric` = `"instructions"`, `unit` =
  `"instructions"`, `type` = `"number"`.

- Input format 2 (see the proposal's "several metrics per benchmark"):
  `benches: { "<id>": { "<metric>": { "value", "runner"?, "spread"? } } }`. The
  collector accepts both. A format-2 metric becomes `metric` = `"<metric>"` when
  `runner` is absent or null, and `"<metric>@<runner>"` when it is present, so
  values from different runners are never in one series. `spread` (the value's
  run-to-run spread, relative: the whole width over the value, e.g. `0.0044`)
  goes into the chunks' `spread` (below). `langsframew report rust-bench`
  writes format 2 from Gungraun and Criterion (the Benchmarks guide's
  "Rust").

- Shard: `{ "benches": { "<id>": { "<metric>": value } } }`.

#### Ledgers

A bench repo's `accepted-regressions.yaml` names its `limits`, and records
the growths beyond them that its CI gate let through: `accepted` entries
(`pr`, `bench`, `metric`, `max_percent`, `reason`) and `removed` ones (`pr`,
`bench`, `renamed_to`?, `reason`). `limits` maps each gated metric, named as
the dataset names it (`instructions`, `wall_ns@<runner>`), to its limit in
percent, 0 or more (see "Steps"). The collector reads the file at the tip of
the repo's `default_branch` and writes a `ledger` entry for each, accepted
first, in file order:
`{ "kind": "accepted" | "removed", "pr", "bench", "metric", "max_percent", "renamed_to", "reason", "version" }`
(`metric` and `max_percent` are `null` on removals, `renamed_to` on
acceptances; a missing `reason` is `null`). An `accepted` entry without
`metric`, or `limits` that aren't such a map, make it a ledger that doesn't
parse. `langsframew gate bench` holds a pull request's entries to stricter
rules (the Benchmarks guide's "Gating pull requests"); the collector reads
them as above.

`version` is the index (into `versions`) of the first version whose measured
`commit` contains the pull request's merge, or `null` when there is none (not
measured yet, or the pull request isn't found). The merge is the first-parent
commit on the default branch whose subject starts `Merge pull request #<pr> `
or ends `(#<pr>)`. A ledger file that is missing or doesn't parse gives `[]`
and a warning; the source is still published.

A conformance source's ledger acknowledges regressions, and weakened claims, instead:
`acknowledged` entries (`subject`, the column as in "conformance";
`feature`; one of `pr` or `commit`; `reason`?), written as
`{ "kind": "acknowledged", "subject", "feature", "pr", "commit", "reason", "version" }`
(the anchor not given is `null`). `version` is found as above, from the pull
request's merge or from `commit` itself; it decides where the entry applies
(see "Verdicts"). Acknowledge with the change that dropped the claim, so the
entry applies from the version that measured it.

#### Steps

A **step** is a bench metric's move of more than its limit between two
consecutive versions. Limits are read by version: each version's are the
ledger's `limits` at its measured `commit`, and the move from version `i - 1`
to `i` is judged by version `i - 1`'s, the ones the changes after it were
gated by. A ledger missing at a commit names no limits there, nor does one
that doesn't parse there (with a warning). So a metric without a limit has no
steps, and neither has a source whose ledger never names `limits`. A limit
on a metric that no version reports is a warning.

They're in their own file, `steps.<hash>.json` (the index's `steps`), which
the site loads after the chart is drawn: a history can have many of them.
In version order, then by bench and metric:

```json
{ "steps": [ { "version": 12, "bench": "framing/decode/jsonrpc@1/16", "metric": "instructions",
               "from": 4718, "to": 4769, "percent": 1.08, "limit": 1,
               "status": "accepted", "entry": 0 } ] }
```

- `version` is `i`; `from` and `to` are the values at `i - 1` and `i`. Both
  must be numbers, and `from` not 0.
- `percent` is the change, in percent of `from`; `limit` is the limit that
  judged it.
- `status`: a rise is `accepted` when an `accepted` entry has its `bench` and
  `metric` and `version` = `i`, and `entry` is that entry's index in `ledger`;
  otherwise it's `unexplained`, and `entry` is `null`. A drop is an
  `improvement`.


### `fuzz`

Input: a report written by the `report-fuzz` action, such as core's
`core.fuzz.json`, or the runtime's `rust.fuzz.json`
(`runtime/fuzz/README.md#the-report` in the runtime). The `runtime` field and
`proptest` are optional.

- Metric rows per target: `key` = target, `metric` ∈ `executions`, `corpus`,
  `findings`, `seconds`; `type` = `"number"`. A target with `error` has `null`
  for all four in that version (a gap, never a zero).

- A `proptest` verdict other than `pass` / `fail` is `null`.

- Metric rows per property: `key` = `proptest/<property>`, `metric` =
  `"verdict"`, `type` = `"verdict"`, values `"pass"` / `"fail"` / `null`.

- One row `key` = `proptest`, `metric` = `"cases"`, `type` = `"number"`.

- Shard: the input report unchanged except `commit`, `toolchain`, `date`,
  `run` (already in the version).


### `conformance`

Input: a claims report (`<name>.claims.json`):

```json
{
  "format": 1, "commit": "…", "run": "…", "toolchain": "…", "against"?: "1.0",
  "subjects": [
    { "name": "clox", "axes": { "target": "x86_64-unknown-linux-gnu" }, "role"?: "core", "commit"?: "…",
      "claims": { "<feature>": { "state", "level"?, "proven_by"?, "failing"?,
                                 "fuzzed_by"?, "benched_by"?, "note"?, "tracking"? } } }
  ]
}
```

A subject's column is its `name`, then its `axes` in key order:
`clox[target=x86_64-unknown-linux-gnu]` (just `clox` without axes). Neither
may contain `/`. `commit`, `run` and `toolchain` are the version's, as for
the other kinds. A subject's own `commit` says it was measured at another
one: see "Columns published apart". A claim may also name the rest of its evidence: `fuzzed_by`,
keys of the source's `evidence.fuzz` source (a target, or
`proptest/<property>`), and `benched_by`, keys of its `evidence.bench`
source. Both are lists of strings; see "Evidence". `against` is the
version of the project the claims were checked against; a subject's
`against` axis overrides it (see "Catalog versions"). `role` is the catalog's
role the subject fills (see "Roles"). A report without a
`subjects` list doesn't parse.

- Metric rows, `key` = `<subject>/<feature>` (subject = the column), all
  `type` = `"state"`:
  - `metric` = `"state"`: what the implementation **says**, `"supported"` /
    `"partial"` / `"ignored"` / `"unsupported"` / `null` (also for any other
    value).
  - `metric` = `"level"`: what its evidence **reached** on the feature's
    ladder: the reported level, lowered to the highest one whose checks pass
    (see "Evidence"), or `null`. Only when the claim has a `level` field. A
    level that isn't on the feature's ladder is `null`.
  - `metric` = `"verdict"`: computed by the collector, see "Verdicts". A
    parent's, rolled up from its parts, has no `state` row (see
    "Composition").
  - `metric` = `"contradicted"`, `"weakened"`, `"premature"`, `"out-of-role"`: `true` when the claim is
    flagged (see "Verdicts", "Composition" and "Roles"). Only at the versions where it is.

- `index.features`: the source's catalog: `features` in the sources file, else
  its project's `catalog`; `{}` when it has neither.

- Shard: `{ "subjects": { "<subject>": { "<feature>": { state, level, reported_level, lowered, proven_by, failing, fuzzed_by, benched_by, note, tracking, flags, absent } } } }`
  with absent fields as `null` and `proven_by` / `failing` / `fuzzed_by` /
  `benched_by` as sorted lists (`null` when absent). `level` is the checked
  level, as in the `level` row (`null` for a level not on the ladder);
  `reported_level` is as reported. `lowered` is `null`, or why `level` is
  below `reported_level` (see "Evidence"). `flags` is `null`, or
  `{ "<flag>": [ids] }` for each flag the claim carries: for `contradicted`,
  its `failing` ids, or the parts that disagree with it (see "Composition");
  for `weakened`, the ids that left `proven_by` (see "Verdicts"). `absent` is `null` when the feature has no `tests`, else the
  feature's tests (expanded) in neither `proven_by` nor `failing`; for
  `premature`, the feature's `since`; for `out-of-role`, the subject's role. A shard also carries
  `"against": { "<subject>": "<version>" }`, each subject's `against` (`{}`
  when none says), `"roles": { "<subject>": "<role>" }`, each subject's role by
  the catalog's current id (`{}` when none names one), `"evidence": { "fuzz": "<version id>" | null }`: the
  evidence source's version the checks read, and, when the catalog has
  parents, `"parts": { "<subject>": { "<parent>": { "proven": [ids], "missing": [ids] } } }`:
  each parent's counted parts, those `proven` and the rest (see
  "Composition").

#### Catalogs

A catalog lists a project's features and how strong the evidence for each
must be. It lives in the project's repository; the sources file points at it.
Two formats, by extension:

- `.yaml`, the general one:

  ```yaml
  # $schema: https://kinflou.github.io/langsframew/schema/catalog.json
  project: example                              # the declared project it belongs to
  suite: tests.json                             # optional: see below

  ladder:
    - id: behaviour
      # weakest first, distinct; a level may be `{ id, by, within? }`: checked
      # against the claim's evidence (see "Evidence"), `by` = fuzz, `within`
      # the evidence's greatest age in days (a positive integer)
      levels: [builds, passes, { id: fuzzed, by: fuzz, within: 30 }]

  feature:
    - id: closures                              # a parent: see below
    - id: closures/upvalue-capture              # unique
      title: Closures capture upvalues          # default: the id
      description: "…"                          # optional
      ladder: behaviour                         # optional
      requires: passes                          # optional: a level of its ladder
      tests: [test/closures/*]                  # optional: ids or globs, see below
      since: "1.1"                              # optional: a release, or `unreleased`; see below
      replaces: [closures/capture]              # optional: ids it had before, see below
      parent: closures                          # optional: the feature it is a part of, see below
      optional: true                            # optional, with a `parent`: default false

  role:                                         # optional: see "Roles"
    - id: core                                  # unique
      title: Core                               # default: the id
      description: "…"                          # optional
      features: [closures]                      # ids, or globs over the features' ids
      replaces: [kernel]                        # optional: ids it had before
  ```

- `.json`: the same, with the features under `features` instead of
  `feature`: `{ "project", "suite"?, "ladder"?: [...], "role"?: [...], "features": [{ id, title,
  description, ladder?, requires?, tests?, since?, replaces?, parent?, optional? }] }` (as the specification's
  `features.json`). Without `ladder`, it's a plain features list.

A feature's `tests` are the tests that prove it, named by the language (see
"Verdicts"): a non-empty list of test ids and globs. `suite` is the path of a
file in the catalog's repository, read at the same tip, listing every test id
in the language's suite as a JSON array of distinct non-empty strings (a
script writes it). Globs expand against it: `*` and `?` stay within a `/`
segment, `**` crosses them, `[…]` is a class, and an entry without `*`, `?`
or `[` is an exact id. These are errors:

- a glob in `tests` without a `suite`, since only the suite's list can say
  which tests a glob means;
- with a `suite`, an exact id it doesn't list, or a glob that matches none of
  its ids;
- a `suite` file that's missing, or isn't an array of distinct ids.

`index.features` carries each feature's `tests` as written.

A feature's `since` is the release of the project that added it: the
version of a tag of the project's `repo` (matched by its `tag`, as for
cycles), or `unreleased` for a feature no release has yet. Anything else
is an error. A feature's `replaces` lists the ids it had before (a rename),
or the id it was split out of (each part lists it): a non-empty list of
distinct ids, none of them still in the catalog, or it's an error. Both are
carried to `index.features` as written; `since` decides which features
apply to a claims report (see "Catalog versions"), and `replaces` renames
claims (see "Renames").

A feature's `parent` is the feature it is a part of: a feature in the
catalog whose id its own extends, by a `/` and more (`classes` for
`classes/inheritance`), so there's no cycle. A part may have parts of its
own. `optional`, `true` or `false` (the default), marks a part the language
lets an implementation leave out, and only a feature with a `parent` may set
it to `true`. A part can't be older than its parent: its `since` is at or
after the parent's, and a parent with a `since` can't have a part without
one. Both are carried to `index.features` (`parent` is `null` without one);
they decide parents' verdicts (see "Composition").

A catalog that doesn't parse, breaks a rule above, or names no `project` or
another project than its source's matrix's, unpublishes the source.

#### Columns published apart

A project tested on many targets needn't wait for the slowest: each may
publish its own column when it is done (`langsframew publish --merge`, or
`publish-report` with `merge: true`). The published report keeps the other
columns, and:

- **The report's `commit`** is the newest any publish measured.
- **A column measured at another commit** names it, as its subject's `commit`.
  A newer result for it replaces it, and an older one is skipped.
- **Consecutive reports of one `commit` are one version**, the last of them,
  however many publishes it took. This holds for every conformance source.
- **`index.versions[].measured`** is `{ "<column>": "<commit>" }`, the columns
  whose commit isn't the version's (`{}` when none; only on a conformance
  source). The site marks them.
- **Locations** resolve at the version's `commit` for every column, unless the
  report's `sources` names another.
- **A column is kept until it's replaced.** To retire one, publish the whole
  report without it, without `merge`.

#### Evidence

A claim's `level` is what the implementation reports. A ladder level with a
`by` is **checked**: the collector looks up the claim's evidence in the source
the conformance source's `evidence` names for it, and a level whose check
fails isn't reached. The **checked level** is the highest level, at or below
the reported one, such that every level up to it with a `by` passes; levels
without one are taken as reported. It is what the `level` row and the
shard's `level` hold, and what the verdict reads.

`by: fuzz` passes when all of these hold:

- the source's `evidence.fuzz` is set and that source is published;
- it has a version dated at or before the claim's version (the newest such is
  the one read, and the shard's `evidence.fuzz` names it), and with `within`,
  dated no more than that many days (of 24 hours) before it;
- the claim's `fuzzed_by` names at least one key;
- at that version, each key is a target with `executions` above 0 and
  `findings` 0, or a `proptest/<property>` whose verdict is `pass`.

`lowered` says why one didn't:
`{ "from": "<reported level>", "level": "<the level whose check failed>", "why": [ { "key", "reason" } ] }`,
`reason` one of:

| `reason` | `key` | When |
|---|---|---|
| `"no source"` | `null` | no `evidence.fuzz`, or that source is unpublished |
| `"no version"` | `null` | the fuzz source has no version on or before the claim's |
| `"stale"` | `null` | the version read is older than the level's `within` |
| `"none named"` | `null` | `fuzzed_by` is absent or empty |
| `"missing"` | the key | the key has no value at that version (an `error` target too) |
| `"not run"` | the key | `executions` is 0 |
| `"findings"` | the key | `findings` is above 0 |
| `"failing"` | the key | the property's verdict isn't `pass` |

`why` lists every failing key, in `fuzzed_by` order. A source whose catalog has
a `by: fuzz` level but no `evidence.fuzz` is a warning.

`benched_by` isn't checked: a benchmark measures what a feature costs, not
whether it works. Its keys are carried as reported, and the site shows the ones
it finds in the `evidence.bench` source.

A version's checks read the fuzz source's history, which doesn't change, so
they only regrade when the catalog does (a level gains or loses its `by`, or
its `within` changes).

#### Catalog versions

A feature's `since` says when it entered the project; a report's `against`
says which version its claims were checked against. Both name a release of
the project (a tag of its `repo`, as for cycles, oldest first) or
`unreleased`, newer than every release.

- **A feature whose `since` is later than a subject's `against`** doesn't
  apply to it. Unclaimed, it's `n/a`: a `verdict` row with no `state` row,
  shown greyed out and left out of rollups. Claimed, it keeps its verdict
  and is flagged **`premature`**: the report says one version, its claims
  another.
- **A subject without `against`** (none on the report, no axis) is checked
  against every feature, as before.
- **`n/a` isn't a drop:** a claim `proven` before and `n/a` now (a report
  moved to an older version) isn't `regressed`, and a later claim is
  compared with the last one that applied.
- **An `against` that names no release of the project** unpublishes the
  source, as a report that doesn't parse does. A source without a catalog
  has no `since`, so its `against` isn't read.
- **Several versions in one run** use an axis, `axes: { against: "1.0" }`,
  which names the column as any axis does. The report's `against` never
  enters the column, so adding it keeps a column's history.

#### Roles

A role is a kind of implementation that answers for some of the features
only, such as a core that leaves the codecs to its host. The catalog defines
it, and a subject names the one it fills (`"role": "core"`), so what each kind
owes is the project's decision, not the implementation's.

- **A role's `features`** are ids and globs over the catalog's ids, with the
  syntax of `tests`. A feature brings its parts, and its parents, whose
  verdicts come from it (but not their other parts). An id the catalog
  doesn't have, or a glob that matches none, is an error.
- **A feature outside the subject's role** doesn't apply to it. Unclaimed,
  it's `n/a`, as in "Catalog versions". Claimed, it keeps its verdict and is
  flagged **`out-of-role`**: the role says one thing, the claims another.
- **A feature inside it** reads as without a role: unclaimed, it has no
  verdict. A subject without a `role` answers for every feature.
- **Taking another role can't hide a drop.** A feature that was `proven`
  while the subject answered for it, and is unclaimed and outside its role
  now, is `"regressed"` (with no `state` row) until an `acknowledged` entry
  makes it `n/a`. The catalog is read at the tip, so when it changes what a
  role covers, that holds for every version and nothing regresses.
- **`replaces`** lists the ids a role had before: reports naming one read as
  the role. An id is in one role's `replaces` at most, and isn't a role.
- **A role the catalog doesn't have** unpublishes the source, at any version
  of the report: rename a role with `replaces`, and keep one that published
  reports name.
- **Retired features** are in no role, and aren't flagged.

#### Renames

Before levels and verdicts, claims under a feature's former ids are read as
the feature:

- **An id in one feature's `replaces`** is renamed to it, at every version:
  its rows (`<subject>/<old>` becomes `<subject>/<new>`), its shard entry,
  and `acknowledged` ledger entries naming it (the index's `ledger` shows
  the new id). Its history carries over, so a claim proven under the old id
  and dropped under the new one is `regressed`.
- **An id in several features' `replaces`** (a split) isn't renamed: no
  single feature is the old one.
- **A subject claiming two ids that read as one feature** (the old and the
  new, or two old ones) at one version unpublishes the source, since neither
  claim can be picked.
- **A claimed id not in the catalog** after renaming (a split's old id, or a
  feature removed with no replacement) is **retired**: it joins
  `index.features` with `retired: true`, its `title` the id, `optional`
  `false` and every other field `null`. The site shows it greyed out, after the catalog's features,
  at versions with a claim on it, and leaves it out of rollups.

#### Composition

A parent's verdict, in each column at each version, comes from its parts,
after every part's own:

- **A part counts** when it isn't `optional` and applies to the version:
  not `n/a`, nor flagged `premature`. One outside the subject's role doesn't
  count either, whatever its verdict (see "Roles").
- **A parent with counted parts, at least one of them claimed**, rolls up:
  `"proven"` when every counted part is `proven`, `"partial"` when some are,
  `"unproven"` when none is. Any other verdict of a part, or no claim, counts
  as not proven. The shard's `parts` lists the counted parts, `proven` and
  `missing` (the rest), each sorted by id.
- **A part that is a parent** is rolled up first, and counts with its
  rolled-up verdict.
- **A parent the column claims** keeps its own claim's verdict. When that and
  the roll-up disagree on `proven` (one is, the other isn't), the claim is
  flagged `contradicted`, and its shard `flags` names the parts that
  disagree: the `missing` ones when the claim is `proven`, else the `proven`
  ones. A claim its `failing` tests already contradict keeps those ids.
- **A parent that was `proven`** at an earlier version, by its own claim or
  rolled up, is `"regressed"` when it isn't now. An `acknowledged` entry on
  the parent's id forgets that, as for any claim.
- **A parent with no counted part claimed**, and no claim of its own, has no
  `verdict` row; one that is `n/a` stays so.

The site nests parts under their parent, and its rollups and the summary
count parts rather than parents, so a parent and its parts aren't counted
twice.

#### Verdicts

Per claim (a column and a feature) per version, in version order:

| `verdict` | When |
|---|---|
| `"proven"` | `state` is `supported`, `failing` is empty or absent, every one of the feature's `tests` is in `proven_by` or `failing`, and the feature has no `requires` or `level` is at or above it |
| `"unproven"` | `state` is `supported`, and `level` is below `requires` or `null`, `failing` isn't empty, or some of the feature's `tests` are `absent` |
| `"partial"` / `"ignored"` / `"unsupported"` | the `state` |
| `"regressed"` | any of the above but `proven`, when an earlier version of the same source had it `proven` |
| `"n/a"` | no claim, and the feature's `since` is later than the subject's `against` (see "Catalog versions"), or it's outside the subject's role (see "Roles") |
| `null` | `state` is `null` |

An `acknowledged` entry in the source's ledger (see "Ledgers") forgets,
from its version on, that its claim was ever proven: a drop at that version is
its state, not `regressed`. A later drop, after the claim is proven again, is
a regression again.

A `supported` claim with `failing` tests is flagged **`contradicted`**: the
claim says one thing, its evidence another, so it isn't `proven` at any
level. `partial` with `failing` isn't flagged, since that's how `partial`
explains itself.

A `proven` claim whose `proven_by` lost ids since the last version that had
the claim is flagged **`weakened`**: a deleted failing test leaves it proven
with less behind it. The verdict stays; the flag says to look. An
`acknowledged` entry at that version clears it (a rename, a deliberate trim),
as it clears a regression. A feature with `tests` isn't flagged, since the
catalog decides which tests count.

A feature's `tests` decide its evidence: a `supported` claim is `proven` only
when it ran every one of them (in `proven_by` or `failing`) and none failed,
whatever `level` it reports, so an implementation can't prove a feature with
its easiest tests. `proven_by` ids beyond them don't count. A feature without
`tests` is read as before.

`level` here is the checked level (see "Evidence"): a claim reported at
`fuzzed` whose fuzz target found a crash is `unproven` when the feature
requires `fuzzed`.

Without `requires` the state decides, which is how every claim was read
before catalogs. The catalog is read at the default branch's tip, so a
change to `requires` or `tests` (or the suite) regrades the whole history on
the next run. A test added to a feature makes every version that didn't run
it `unproven`, so a later one isn't `regressed`: the bar moved, not the
implementation.

**A matrix combines sources.** The site shows every source with the same
`matrix` as one table. Their histories are separate, so a matrix "version" is
a point in time: each source at its newest version on or before that date.
Labels can repeat across sources, so the site's URLs name a version as
`<source id>:<label>` (`?a=codegen-rust:unreleased-dev.1`).


### `size`

Input (`<name>.size.json`):

```json
{
  "format": 1, "commit", "toolchain", "run",
  "artifacts": { "<id>": { "bytes": N, "gzip_bytes": N? } }
}
```

`<id>` names the artifact, path-like (`ffi/cdylib`, `cli`). What it was built
for goes in `targets` (see "Targets"), whose values have the same two fields:

```json
{ "artifacts": { "cli": { "targets": {
    "x86_64-linux": { "bytes": 42165328, "gzip_bytes": 12363451 },
    "aarch64-linux": { "bytes": 39874112, "gzip_bytes": 11820934 } } } } }
```

- Metric rows: `key` = artifact id, `metric` ∈ `bytes`, `gzip_bytes`, each with
  `@<target>` for a target's, `unit` = `"bytes"`, `type` = `"number"`. Lower is
  better.

- Shard: `{ "artifacts": { "<id>": { "bytes"?, "gzip_bytes"?, "targets"?: { "<target>": { "bytes", "gzip_bytes" } } } } }`.


### `compile`

Input (`<name>.compile.json`):
`{ "format": 1, "commit", "toolchain", "run", "runner", "profile", "total_seconds": x, "units": { "<crate>": { "seconds": x } } }`
(a clean build of the workspace; the `report-rust-compile` action reads the unit
data embedded in `cargo build --timings`'s report, because cargo has no
`--timings=json` output, nightly included; `total_seconds` is the end of the
last unit, `units` sums a crate's units, build script included).

- Metric rows: `key` = crate, plus `key` = `total` for `total_seconds`;
  `metric` = `"seconds@<runner>"` (wall time is per runner, like bench format
  2), `unit` = `"s"`, `type` = `"number"`. Lower is better.

- Shard: the input without the envelope fields.


### `coverage`

Input (`<name>.coverage.json`):
`{ "format": 1, "commit", "toolchain", "run", "tool", "totals": C, "units": { "<unit>": C } }`
where `C` = `{ "lines": { "covered", "total" }, "functions": { … }?, "branches": { … }? }`
and a unit is a crate (Rust) or a top-level source directory (TypeScript).

- Metric rows: `key` = unit, plus `key` = `total` for `totals`; `metric` ∈
  `lines`, `functions`, `branches` (those present); value = covered ÷ total ×
  100, rounded to 2 decimals (`null` when total is 0); `unit` = `"%"`, `type` =
  `"number"`. **Higher is better.**

- Shard: `{ "totals": C, "units": { … } }` with the raw counts.


### `ci`

No producer and no report file: the collector reads workflow runs from the
GitHub REST API (`GET /repos/{owner}/{repo}/actions/runs`, token from
`GITHUB_TOKEN` or `GH_TOKEN` when set). A source is
`{ id, kind = "ci", title, repo }`.

- **Versions** are completed runs on the repo's `default_branch` whose event is
  `push`, `schedule` or `workflow_dispatch`, newest 1000 at most. `id` =
  `run-<run id>`, `commit` = the run's `head_sha`, `date` = `run_started_at`
  (else `created_at`), `run` = its `html_url`; cycles and labels as for every
  version.

- Metric rows: `key` = workflow name; `metric` ∈ `duration_s` (`updated_at` −
  `run_started_at`; `unit` `"s"`), `attempts` (`run_attempt`; a value above 1
  is a rerun), `conclusion` (`type` `"verdict"`: `success` → `"pass"`,
  `failure` / `timed_out` → `"fail"`, anything else → `null`). A version only
  has values for its own workflow; the rest are `null`.

- `attempts` has `unit` `null` and `better` `"lower"`; `duration_s` has `unit`
  `"s"`, `better` `"lower"`; `conclusion` has `better` `null`.

- A ci version belongs to exactly one workflow: the one whose rows are non-null
  in it (the rest are `null`).

- A "last N days" window over ci versions counts back from the **newest run's**
  `date`, not from the current time, so a quiet repo still shows its history.

- Sizes are decimal: 1 KB = 1000 bytes, 1 MB = 1000 KB (sites format `bytes` that way).

- Shard: `{ "workflow", "event", "conclusion", "run_attempt", "duration_s", "html_url" }`.

- Without a token the API allows 60 requests an hour, which is enough for a
  local run of a few sources; CI passes the job's token.


### Which way is better

The site needs to know whether a rise is good or bad: `coverage`, and fuzz
`executions` and `corpus`, are higher-is-better; fuzz `seconds` and `cases`
are neither, as they say how long and how much a run tested; every other
number is lower-is-better. The collector writes the answer into each metric
row as `better`; `verdict` and `state` rows have `null`. (A ci `attempts`
count is lower-is-better like the rest.)


## Running

```
langsframew collect [--sources sources.yaml] --out site/static/data \
    [--cache .cache/repos] [--local runtime=/path/to/runtime ...] [--strict] [--no-network]
```

- `--cache` keeps blobless clones between runs (`git clone --filter=blob:none
  --no-checkout`, then `git fetch --tags` and each needed branch).

- `--local name=path` reads an existing checkout instead of cloning. It uses
  that checkout's `origin/<branch>` refs and tags, and never writes to it.

- `--no-network` skips the GitHub API: `ci` sources are unpublished ("ci needs
  the network"). Repositories are still cloned or fetched in the cache.

- A `ci` source's `branch` in the index is the repo's `default_branch` and its
  `path` is `null`; the repo clone (cache or `--local`) is used for tags and
  ancestry only, so a repo without a matching tag has every run `unreleased`.
  An API failure (rate limit, network) unpublishes that source with the reason.

- Exit status: `0` on success, `2` on a bad sources file (or bad
  arguments), `1` with `--strict` when any source is unpublished. If a
  `--local` or cache repository can't be read the sources using it are
  unpublished.

- `generated` in the manifest is the current time, or `SOURCE_DATE_EPOCH`
  when that is set; `run` is `null` then. Nothing else in the output depends on
  anything but the input.

- `--out/sources/` is deleted at the start of every run, so stale hashed files
  don't pile up; nothing else outside it is removed.

- `--strict` exits non-zero when any source is unpublished (for local checks;
  CI doesn't pass it).

- It needs `git` on PATH.

`langsframew synthetic --scale N --out <dir>` writes a dataset in the same
format, N times today's size (versions and metrics), for the site's
performance budget test.
