# Ledgers

A ledger is a file in a repository that lists the changes its CI let through
on purpose, each with the pull request (or commit) that made it and the
reason. The name comes from bookkeeping: an accounting ledger records every
entry against an account, so the books can be checked later. Here the
entries explain the history: without them, a deliberate change and a
mistake look the same on the site.

Your CI decides what gets merged; for benchmarks, langsframew's
[gate](../setting-up/benchmarks.md#gating-pull-requests) can decide, if you
want it to. The ledger is how the repository tells langsframew, and the
people reading the site, which of the changes that look bad were intended.


## Two kinds

| Source kind | What a change that looks bad is | What the ledger records | What the site shows |
|---|---|---|---|
| `bench` | a metric that rose more than its limit (a [step](../reference/glossary.md#step)) | `accepted` slowdowns, and `removed` (or renamed) benchmarks | the step as **accepted**, with its reason, instead of **unexplained** |
| `conformance` | a [proven](../reference/glossary.md#proven) claim that stopped being proven, or lost tests from `proven_by` | `acknowledged` drops and trims | the claim's plain state, with the reason, instead of **regressed**; no **weakened** flag |

Other kinds have no ledger.


## Where it lives

The ledger is a YAML file in the measured repository, at a path
the source names in the config repository's `sources.yaml`:

```yaml
source:
  - id: runtime-bench
    kind: bench
    repo: runtime
    branch: reports
    path: reports/rust.bench.json
    ledger: core/benches/accepted-regressions.yaml
```

The collector reads it from the tip of the repository's **default branch**,
not from the reports branch, so an entry is part of the code change it
explains: add it in the same pull request. A bench ledger's limits are the
exception: they're read at each version's commit (see below). A ledger that's missing or
doesn't parse counts as empty, with a warning; the source is still
published.


## Which version an entry applies to

An entry names a pull request (`pr`) or a commit (`commit`), not a version.
The collector finds the first [version](../reference/glossary.md#version)
whose measured commit contains that change:

- for `pr: 76`, the merge on the default branch whose subject starts
  `Merge pull request #76 ` or ends `(#76)` (GitHub's merge and squash
  commits);
- for `commit`, that commit itself.

That version is where the entry applies. When the change hasn't been
measured yet, the entry is listed but applies nowhere, until a version
contains it.


## Benchmark ledgers

`core/benches/accepted-regressions.yaml`
```yaml
# $schema: https://kinflou.github.io/langsframew/schema/bench-ledger.json
limits:
  instructions: 1
accepted:
  - pr: 76
    bench: framing/decode/jsonrpc@1/16
    metric: instructions
    max_percent: 1.1
    reason: Validates the header before decoding.
removed:
  - pr: 80
    bench: rpc/old-answer
    renamed_to: rpc/answer
    reason: Renamed with the RPC module.
```

- **`limits`**: each gated metric's limit, in percent. A move of more than
  it from one version to the next is a step. A metric without a limit has no
  steps, and needs no entries.
- **`accepted`**: a slowdown of `bench`'s `metric`, by at most `max_percent`,
  that pull request `pr` brought on purpose. A step on that benchmark and
  metric at the version that measured the pull request is shown as accepted,
  with the reason. A step at any other version, or on another benchmark or
  metric, is still unexplained.
- **`removed`**: a benchmark that pull request `pr` removed, and its new name
  in `renamed_to` if it was renamed, so the site can say why the series ends
  and where it continues.

Limits can change, and a change mustn't rewrite the past. Each version's
limits are the ledger's at the commit it measured, and the step from one
version to the next is judged by the earlier version's limits: the ones the
changes in between were gated by. A version whose ledger names no limits
starts no steps, so history from before the first `limits` has none. See
[Benchmarks](../setting-up/benchmarks.md).


## Conformance ledgers

`runtime/conformance/acknowledged.yaml`
```yaml
# $schema: https://kinflou.github.io/langsframew/schema/conformance-ledger.json
acknowledged:
  - subject: clox
    feature: closures/upvalue-capture
    pr: 214
    reason: Claimed before upvalues were closed on return; reverted until fixed.
```

- `subject` is the column as the matrix names it, axes included
  (`clox[target=x86_64-unknown-linux-gnu]`); `feature` is the catalog id.
- Give `pr` or `commit`, not both.

From its version on, the claim's earlier proven versions are forgotten, so
the drop shows as its state (`unproven`, `unsupported`, …), not
`regressed`. If the claim is proven again later and then drops again, that
second drop is a regression again: an entry covers one drop, not the claim
forever.

An entry also clears a **weakened** flag at its version: a proven claim
whose `proven_by` lost tests, because they were renamed or trimmed on
purpose.

Acknowledge in the pull request that drops the claim, so the entry applies
from the version that measured it. See
[How a feature gets proven](proving-features.md).


## What a ledger isn't

- **Not a way to hide a result.** The numbers and states are unchanged; the
  entry only adds an explanation, and the site shows the reason next to the
  change.
- **Not a gate by itself.** Whether a slowdown or a dropped claim may be
  merged is your CI's decision. For benchmarks, the
  [bench gate](../setting-up/benchmarks.md#gating-pull-requests) can make it,
  holding each pull request to the ledger.

The exact format is in the [data contract](../reference/DATA.md#ledgers).
