# langsframew (the binary)

The collector and the report producers as one binary, replacing the Python
in `collector/` and `.github/actions/*/` ([#15](https://github.com/Kinflou/langsframew/issues/15)).

```sh
cargo run --release -- collect --sources sources.toml --out site/static/data
cargo run --release -- synthetic --scale 10 --out site/static/data
```

| Subcommand | Replaces |
|---|---|
| `collect` | `collector/collect.py`, same flags (`--local`, `--cache`, `--no-network`, `--strict`) and exit codes |
| `synthetic` | `collector/synthetic.py` |
| `report size` | `report-size/report-size.py` |
| `report rust-compile` | `report-rust-compile/report-compile.py` |
| `report rust-coverage` | `report-rust-coverage/report-coverage.py` |
| `report fuzz {target,proptest,combine}` | `report-fuzz/fuzz-report.py` |
| `publish` | `publish-report/publish-report.py` |

`langsframew <subcommand> --help` lists each one's flags.


## Reading git

`collect` runs `git`, a few times per source rather than per version:

- **Cache clones** are fetched in parallel before collecting, one fetch per
  repository for its tags and every branch the sources read.
- **A source's history** is one `git log --raw`, which also names each
  version's report blob. In a blobless clone the blobs not fetched yet come
  in one request, and all of them are read through one `git cat-file --batch`.
- **Release cycles** come from one `git rev-list --topo-order` over the
  release tags: each commit's cycle is the oldest tag that reaches it.
- **Ledgers** find the first version containing each pull request with one
  `git rev-list` over the versions' commits.

On the Comline Observatory's config (31 sources, 11 repositories) a run takes
about 20 s from an empty cache and under 2 s from a warm one.


## Tests

```sh
cargo test
```
