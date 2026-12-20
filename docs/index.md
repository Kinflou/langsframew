# langsframew

What a language and its implementations can **prove**, version by version:
which features each implementation supports and how strong the evidence is,
next to benchmarks, fuzzing, size, compile times, coverage and CI. Every
published version can be opened, and any two (or more) compared.

It observes and doesn't gate: tests, conformance runs and fuzzers run in each
repository's own CI, and blocking a pull request stays that CI's decision.
It began as the [Comline Observatory](https://comlineproject.github.io/observatory/),
which still uses it.


## This book

- **Understanding it.** [How a feature gets proven](proving-features.md):
  from a test suite to a verdict in the matrix, who decides what, and what
  "proven" does and doesn't guarantee. Start here.
- **Setting it up.** [Continuous Integration (CI)](CI.md): publishing a site,
  and the actions that produce reports.
- **Reference.** [Data contract](DATA.md): the exact formats: `sources.yaml`,
  every report kind, catalogs, verdicts and ledgers, and the dataset the site
  reads.
- **Background.** [Design](design.md): why langsframew is shaped this way,
  and proposals not built yet (proving absence, features made of parts,
  declared matrix axes).

Working on langsframew itself: the
[collector](https://github.com/Kinflou/langsframew/tree/main/crates/langsframew)
and the [site](https://github.com/Kinflou/langsframew/tree/main/site) each
have a README in the repository.
