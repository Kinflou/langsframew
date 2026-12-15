# langsframew

What a language and its implementations can **prove**, version by version:
which features each implementation supports and how strong the evidence is,
next to benchmarks, fuzzing, size, compile times, coverage and CI. Every
published version can be opened, and any two (or more) compared.

It began as the [Comline Observatory](https://comlineproject.github.io/observatory/),
which still uses it. Design and scope: [`docs/design.md`](docs/design.md).

It observes and doesn't gate: tests, conformance runs and fuzzers run in each
repository's own CI, and blocking a pull request stays that CI's decision.


## How it fits together

- **A config repository** holds a [`sources.toml`](sources.toml) (format:
  [`DATA.md`](DATA.md)): the project's title, its repositories, every report
  to read, and the conformance matrices with their catalogs.
- **Producers** are the language's repositories' CI. Each commits a JSON report
  to its own `reports` branch; every commit that changes a report is one
  version. Conformance results are claims reports: what each implementation
  says it supports, and how far its evidence got on the feature's ladder
  (DATA.md "conformance", "Catalogs", "Verdicts").
- **`collector/`** (Python standard library) walks those histories and writes
  the dataset; **`site/`** (SvelteKit, static) renders it.


## Documentation

[`docs/`](docs/index.md): setting it up in [CI](docs/CI.md) (publishing a
site, producing reports, versions), the [data contract](DATA.md), and the
[design](docs/design.md).


## Development

- [`collector/`](collector/README.md): running the collector, and its tests.
- [`crates/langsframew/`](crates/langsframew/README.md): the same collector
  and the actions' producers as one Rust binary, which replaces the Python
  ([#15](https://github.com/Kinflou/langsframew/issues/15)).
- [`site/`](site/README.md): running the site, and its budget tests.
- The actions are in [`.github/actions/`](.github/actions/), each with its
  inputs in its `action.yml`.
