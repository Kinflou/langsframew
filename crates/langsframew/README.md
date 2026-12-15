# langsframew (the binary)

The collector and the report producers as one binary, replacing the Python
in `collector/` and `.github/actions/*/` ([#15](https://github.com/Kinflou/langsframew/issues/15)).
Until that Python is removed, both exist and CI checks they write the same
bytes.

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


## The same bytes

The dataset's file names are hashes of its bytes, so matching Python's output
means matching it exactly. `src/py.rs` reproduces what Python did
implicitly:

- `json.dumps` with sorted keys, compact or indented, with or without
  `ensure_ascii`;
- float `repr` (shortest digits, exponent below -4 or above 15) and `round`
  (half to even on the exact value);
- `sum` over floats with Neumaier's compensation (Python 3.12 and later);
- ints that stay ints through `+`, `sum` and `round`;
- `str()` of a JSON value in an f-string, and truthiness.

`src/pyrandom.rs` is Python's `random.Random`, so the synthetic dataset is
the one `synthetic.py` wrote.

`report size` bundles zlib, so its `gzip_bytes` matches Python's wherever
Python's zlib is the classic one (Ubuntu, Debian, GitHub's runners), and is
the same on every machine.

Where a report or config is malformed in a way Python crashed on or reported
with its own exception text, the binary unpublishes the source or exits with
its own message. Valid input gives the same output.


## Tests

```sh
cargo test
python3 collector/parity.py target/release/langsframew   # after cargo build --release
```

`parity.py` runs both sides on the tests' fixture repository (from a `--local`
checkout and from a cache clone), on the report producers' inputs and on the
synthetic dataset at two scales, and fails on any differing file. With
`--sources FILE` it also collects that config both ways.
