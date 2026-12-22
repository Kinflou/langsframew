# langsframew (the binary)

The collector and the actions' report producers, as one binary. The actions
in [`.github/actions/`](../../.github/actions/) run it; each release attaches
it for Linux (x86_64, arm64) and macOS (arm64), with a `.sha256` per file
([`release.yml`](../../.github/workflows/release.yml)).

```sh
cargo run --release -- collect --sources sources.yaml --out site/static/data
```

- `--local name=path` reads a checkout you already have instead of cloning
  the repository `name` (`--local runtime=../runtime`).
- `--cache DIR` keeps blobless clones between runs.
- `--no-network` skips the GitHub API, so `ci` sources are left unpublished.
  With the network, set `GITHUB_TOKEN` to avoid the 60-requests-an-hour limit.
- `--strict` exits non-zero when any source is unpublished.

DATA.md's "Running" section has the details. A synthetic dataset, for the
site's budget tests or to work on the site without collecting:

```sh
cargo run --release -- synthetic --scale 10 --out site/static/data
```

| Subcommand | Action |
|---|---|
| `collect` | `build-site` |
| `report size` | `report-size` |
| `report rust-compile` | `report-rust-compile` |
| `report rust-coverage` | `report-rust-coverage` |
| `report rust-bench` | `report-rust-bench` |
| `report fuzz {target,proptest,combine}` | `report-fuzz` |
| `publish` | `publish-report` |
| `gate bench` | `gate-rust-bench`, for Gungraun's benchmarks |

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
