# Declaring a project and its components

Before langsframew can show anything, the config repository's `sources.yaml`
says what is being described: the **project** (a language, or anything else
with features to prove), the **repositories** involved, the **reports** to read,
and the **components** (binaries and libraries) those reports are about. This
page explains how those declarations fit together.

The exact keys and rules are in the [data contract](../reference/DATA.md)
("Inputs", "Projects", "Components", "Catalogs").


## The short version

1. **The project** is declared once, with its own repository and the path of
   its **catalog** there. The catalog is the project's list of features (see
   [How a feature gets proven](proving-features.md)), and it names the project
   it belongs to.
2. **A matrix** names a project. Its rows are that project's features, and
   every conformance source on it is judged against that catalog.
3. **A source** is one report that some repository's CI publishes: claims,
   benchmarks, fuzzing, sizes and so on.
4. **A component** is a binary or a library. It names the project it is part
   of and picks out its rows from every source. The site gives each component
   a page that gathers them.


## Who declares what

| What | Declared by | Written in |
|---|---|---|
| The project's features and their bar | the project | its catalog, in its own repository |
| Which project a catalog belongs to | the project | the catalog's `project` |
| That the observatory describes the project | the config repository | `sources.yaml`'s `project` |
| Which matrix shows which project's features | the config repository | `sources.yaml`'s `matrix` |
| Where each report is | the config repository | `sources.yaml`'s `source` |
| Which rows belong to which binary or library | the config repository | `sources.yaml`'s `component` |

The catalog and the sources file each say which project they are about, and
the collector checks that they agree. So a conformance source pointed at the
wrong catalog is unpublished with a reason; it isn't judged against the wrong
features.


## A worked example

Lox has a repository, `lox`, that holds its catalog and its test suite. It
has two implementations, each in its own repository: `jlox` (Java, a
tree-walking interpreter) and `clox` (C, a bytecode virtual machine). Each
implementation's CI publishes a claims report, and `clox` also publishes
benchmarks and a fuzz campaign.

### 1. The catalog names its project

`lox/features.yaml`
```yaml
# $schema: https://kinflou.github.io/langsframew/schema/catalog.json
project: lox

ladder:
  - id: behaviour
    levels: [builds, passes, { id: fuzzed, by: fuzz }]

feature:
  - id: closures/upvalue-capture
    title: Closures capture upvalues
    ladder: behaviour
    requires: passes
```

`project: lox` is the only line a catalog needs for this. Everything else is
covered in [How a feature gets proven](proving-features.md).

### 2. The sources file declares the rest

`sources.yaml`, in the config repository
```yaml
# $schema: https://kinflou.github.io/langsframew/schema/sources.json
site:
  title: Lox Observatory

project:
  - id: lox
    title: Lox
    description: A small scripting language.
    repo: lox               # its tags are the language's releases
    catalog: features.yaml  # a path in that repository


repo:
  - name: lox
    url: https://github.com/example/lox
    default_branch: main
    tag: '^v(?P<version>.+)$'

  - name: jlox
    url: https://github.com/example/jlox
    default_branch: main
    tag: '^v(?P<version>.+)$'

  - name: clox
    url: https://github.com/example/clox
    default_branch: main
    tag: '^v(?P<version>.+)$'


matrix:
  - id: lox
    description: Lox features × implementations.
    project: lox


source:
  - id: jlox-claims
    kind: conformance
    matrix: lox
    title: jlox
    repo: jlox
    branch: reports
    path: jlox.claims.json

  - id: clox-claims
    kind: conformance
    matrix: lox
    title: clox
    repo: clox
    branch: reports
    path: clox.claims.json
    evidence: { fuzz: clox-fuzz, bench: clox-bench }

  - id: clox-bench
    kind: bench
    title: clox
    repo: clox
    branch: reports
    path: clox.bench.json

  - id: clox-fuzz
    kind: fuzz
    title: clox
    repo: clox
    branch: reports
    path: clox.fuzz.json

component:
  - id: jlox
    type: binary
    project: lox
    match:
      jlox-claims: [jlox]            # conformance: the subject's name

  - id: clox
    type: binary
    project: lox
    match:
      clox-claims: [clox]
      clox-bench: ['**']             # every benchmark
      clox-fuzz: ['**']
```

The project, matrix and catalog say what the matrix's rows are. The sources
say where each implementation's results come from. The components say which
of those results are each binary's.

### 3. What the site shows

- `/conformance/lox/`: the matrix, headed by its project. There is one row per
  feature in `lox/features.yaml` and one column per subject (`jlox`, `clox`,
  each with its axes).
- `/implementation/lox-clox/`: one source's columns alone, one per target.
  `/implementation/` lists both sources, with what compares them.
- `/component/clox/`: clox's own page. It is marked as part of Lox and holds
  its claims, benchmarks and fuzz targets together. jlox has the same page,
  with only its claims.
- Every source also keeps its own page, as before.


## Components in more detail

`match` maps a source id to glob patterns over that source's keys:

- For a conformance source, a pattern matches the **subject's name**, without
  its axes. So `clox` covers `clox[target=x86_64-unknown-linux-gnu]` and every
  other target.
- For any other source, it matches the row's **key**: a benchmark id, a fuzz
  target, `proptest/<property>`, an artifact, a crate, a CI workflow.
- `*` stays within one `/`-separated segment, and `**` crosses segments.
  `['vm/**']` takes a source's `vm` rows, and `['**']` takes the whole source.

A row can belong to more than one component. For example, a library and the
binary that links it can both claim the library's benchmarks. A pattern that
matches nothing is reported as a warning at collection, which is how you find
out that a renamed subject or benchmark has left its component.

`type` is `binary` or `library`, and it only changes how the site labels and
groups the component. `project` is optional, but naming it is what lets the site say
"part of Lox".


## Beyond languages

Nothing in this setup depends on the project being a language. A protocol and
its runtimes, a file format and its readers, or an application and its
binaries all fit the same shape: a project with a repository and a catalog,
and components measured against it.

- **One repository.** When the catalog and the code live together, the
  project's `repo` and its components' sources name the same repository.
  Nothing special is needed.
- **No features to prove.** A site with only benchmarks, CI or sizes needs no
  matrix, and so no project. langsframew's own
  [`sources.yaml`](https://github.com/Kinflou/langsframew/blob/main/sources.yaml)
  is one.
- **More than one project.** Declare each project with its own catalog, give
  each one its own matrix, and name the right project on each component.
- **A per-source catalog.** A conformance source can name its own `features`
  file instead of the project's catalog, but only within the project's
  repository, and that file must still say `project: <id>`.
