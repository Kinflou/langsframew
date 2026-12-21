# Runner

A **runner** is what turns an implementation's tests into a
[claims report](../reference/glossary.md#claims-report): it knows which tests
exercise which feature, and how far each feature's evidence got. It runs in
the implementation's CI; the collector never runs a test.

There are two ways to have one:

- **A script over your test results.** Your suite runs as it always does, and
  a short script reads what it printed or wrote. This fits any language and
  any harness.
- **A harness that asks the implementation itself**, with the
  `langsframew-runner` crate. The suite is a corpus of cases, and the runner
  drives the implementation through them. This fits a language with several
  implementations that should all answer the same cases.

[Conformance tests](../setting-up/conformance.md) covers writing either, and
the workflow that publishes the report.


## The harness

`langsframew-runner` is a Rust library, but what it tests needn't be Rust.

- **A case** poses questions and judges the answers to them. Its questions
  depend on the case alone, never on an earlier answer, so every question can
  be sent at once and judged afterwards: an untrusted implementation runs
  once, under a time limit. A case's id is `<feature>/<name>`, which maps it
  to its feature.
- **An implementation** answers the questions: a library called in process,
  or any program speaking newline-delimited JSON on stdin and stdout, in
  whatever language. Each case's questions go as one line, an array of
  requests, and come back as one line of replies.
- **An outcome** is one of three: `Pass`, `Fail(why)`, or
  `NotImplemented(what)`.

What the questions and answers are is yours: an expression to evaluate and
its value, bytes to decode and what they hold, a program and its output.


## Why three outcomes

A test suite usually says pass or fail. A claims report needs one more
answer, because a claim keeps two questions apart:

| The case | Says about the feature | In the claim |
|---|---|---|
| passed | it works | counted for `level`; `state: supported` when every case passed |
| failed | it's there, but wrong | `state: partial`, listed in `failing` |
| not implemented | it isn't there | `state: unsupported` (or `partial`, when only some cases were) |

Without `NotImplemented`, a feature an implementation hasn't started reads
the same as one it has broken, and every missing feature would show as a
regression rather than as not done yet.

The harness works out `state`, `proven_by` and `failing` from the outcomes;
`level` stays yours, since what each level of a ladder means is the
language's definition.
