# Collector

Reads the report histories that a `sources.toml` names and writes the dataset
the site reads, as [`DATA.md`](../DATA.md) describes. Python 3.11+, standard
library only, plus `git`.

```sh
python3 collector/collect.py --sources sources.toml --out site/static/data
```

- `--local name=path` reads a checkout you already have instead of cloning
  the repository `name` (`--local runtime=../runtime`).
- `--cache DIR` keeps blobless clones between runs.
- `--no-network` skips the GitHub API, so `ci` sources are left unpublished.
  With the network, set `GITHUB_TOKEN` to avoid the 60-requests-an-hour limit.
- `--strict` exits non-zero when any source is unpublished.

DATA.md's "Running" section has the details.

A synthetic dataset, for the site's budget tests or to work on the site
without collecting:

```sh
python3 collector/synthetic.py --scale 10 --out site/static/data
```


## Tests

```sh
python3 -m unittest discover -s collector
```
