# Security

Report a vulnerability privately through
[GitHub's private vulnerability reporting](https://github.com/Kinflou/langsframew/security/advisories/new),
not in a public issue.

Fixes go into the next release; the newest `0.x` release is the only one
supported.

What langsframew runs:

- **The collector** reads the git histories and report files that a
  `sources.toml` names, and the GitHub API for `ci` sources. It runs in the
  consumer's CI with that job's token.
- **The actions** run in the calling job. `publish-report` needs
  `contents: write` and must not run on pull requests from forks (see its
  `action.yml`).
- **The site** is static: prerendered pages and JSON, with no server code at
  runtime.
