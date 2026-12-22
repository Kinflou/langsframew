# langsframew

langsframew (Languages Framework) is a framework for describing and proving
programming languages and their implementations as factually as possible,
for any of their versions.


What a language and its implementations can **prove**, version by version:
which features each implementation supports and how strong the evidence is,
next to benchmarks, fuzzing, size, compile times, coverage and CI. Every
published version can be opened, and any two (or more) compared.

It observes; gating is up to you. Tests, conformance runs and fuzzers run in
each repository's own CI, and blocking a pull request stays that CI's
decision, which for benchmarks langsframew can make if you want it to.

