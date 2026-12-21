# langsframew

langsframew (Languages Framework) is a framework for describing and visualizing
data of proofs of programming languages and their implementations.

It makes it possible to track features and facts for any library or binary that
a language is based on or related to, by gathering data that CI/runs gather
about them, all in one place.

What a language and its implementations can **prove**, version by version:
which features each implementation supports and how strong the evidence is,
next to benchmarks, fuzzing, size, compile times, coverage and CI. Every
published version can be opened, and any two (or more) compared.

It observes and doesn't gate: tests, conformance runs and fuzzers run in each
repository's own CI, and blocking a pull request stays that CI's decision.


## How it fits together

- **A config repository** holds a [`sources.yaml`](sources.yaml) (format:
  [`docs/reference/DATA.md`](docs/reference/DATA.md)): the site's title, the
  projects it describes with their catalogs, its repositories, every report
  to read, and the conformance matrices.

- **Producers** are the language's repositories' CI. Each commits a JSON report
  to its own `reports` branch; every commit that changes a report is one
  version. Conformance results are claims reports: what each implementation
  says it supports, and how far its evidence got on the feature's ladder
  (docs/reference/DATA.md "conformance", "Catalogs", "Verdicts"), written by a
  runner: a script, or a harness on **`langsframew-runner`**
  ([`crates/langsframew-runner/`](docs/understanding/runner.md)).

- **`langsframew collect`** ([`crates/langsframew/`](crates/langsframew/README.md))
  walks those histories and writes the dataset; **`site/`** (SvelteKit,
  static) renders it.


## Documentation

The book, at <https://kinflou.github.io/langsframew/>, is built from
[`docs/`](docs/index.md): [how a feature gets proven](docs/understanding/proving-features.md)
(start here), setting it up in [CI](docs/setting-up/CI.md) (publishing a site, producing
reports, versions), the [data contract](docs/reference/DATA.md), and the
[design](docs/design.md).


## Development

- [`crates/langsframew/`](crates/langsframew/README.md): the collector and
  the actions' report producers, as one binary; running it, and its tests.
- [`crates/langsframew-runner/`](docs/understanding/runner.md): the runner
  library producers' CI links; `cargo test -p langsframew-runner` checks its
  claims reports against the collector's own reading.
- [`site/`](site/README.md): running the site, and its budget tests.
- [`docs/`](docs/): the book, in [mdBook](https://rust-lang.github.io/mdBook/).
  Install the version the docs workflow pins, then serve it:

  ```sh
  cargo install mdbook --locked --version 0.5.4
  mdbook serve docs --port 3333 --open
  ```

  It opens <http://localhost:3333> and rebuilds and reloads the page on every
  save under `docs/`. A new page needs a line in
  [`docs/SUMMARY.md`](docs/SUMMARY.md), or the book leaves it out.
  `mdbook build docs` writes the static book to `target/book`, as CI does.
- The actions are in [`.github/actions/`](.github/actions/), each with its
  inputs in its `action.yml`.
