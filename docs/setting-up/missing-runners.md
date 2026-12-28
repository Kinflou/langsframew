# When a runner never comes

GitHub doesn't always have a machine for a job. The job waits, then is
cancelled before its first step. Nothing is wrong with the target, but the run
is red, and whatever waited for that job doesn't happen: a pull request can't
be merged, or no report is published and the site goes on showing an older
commit, with nothing to say why.

It happens with machines in short supply, as
[Apple silicon Macs](https://github.com/orgs/community/discussions/211885) were
in December 2026.


## Telling it from a failure

- The job was cancelled, though nobody cancelled it. It has no steps and no
  log.
- Its annotation says "The job was not acquired by Runner of type hosted even
  after multiple attempts".

Running it again asks for the same kind of machine, and can end the same way.


## Don't let it hold back the others

- **Publish apart what may not arrive.** A target on a runner that is often
  busy publishes its own part when it finishes. Claims can be published a
  column at a time, with `merge: true`: a target that wasn't measured keeps its
  last column, which the site marks with its commit. Other reports are
  published whole, so give such a target a report, and a source, of its own.
- **Publish together what arrives together.** Targets on the same kind of
  runner, such as those emulated on x86_64 Linux, can share one publish, and so
  one commit on the `reports` branch. With `if: ${{ !cancelled() }}`, it
  publishes the columns there are, and a target that failed holds back only
  its own.
- **Don't let a waiting run hold back the next.** Runs in one `concurrency`
  group wait for each other, and a job waiting for a runner counts as running.
  Give each target its own group, and keep what waits for a rare runner in a
  workflow apart from the other reports.

A job that `needs` a matrix waits for all of it, so a target that publishes
apart has its two jobs in a workflow of its own, which the matrix calls:

```yaml
name: claims
on:
  push:
    branches: [main]

permissions:
  contents: read

jobs:
  # Each publishes when it finishes.
  native:
    strategy:
      fail-fast: false
      matrix:
        include:
          - { target: aarch64-macos, os: macos-15 }
          - { target: x86_64-windows, os: windows-2025 }
    concurrency:                     # a newer commit replaces a target's run
      group: claims-${{ matrix.target }}
      cancel-in-progress: true
    permissions:
      contents: write
    uses: ./.github/workflows/claims-target.yml   # measures, then publishes with `merge: true`
    with:
      target: ${{ matrix.target }}
      os: ${{ matrix.os }}

  emulated:
    strategy:
      fail-fast: false
      matrix:
        target: [s390x-linux, powerpc-linux, armv5te-linux]
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@v7
      - run: ./tools/claims.sh ${{ matrix.target }} >${{ matrix.target }}.json
      - uses: actions/upload-artifact@v7
        with:
          name: emulated-${{ matrix.target }}
          path: ${{ matrix.target }}.json

  # Those that were measured, in one commit.
  publish:
    needs: emulated
    if: ${{ !cancelled() }}
    runs-on: ubuntu-24.04
    permissions:
      contents: write
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - uses: actions/download-artifact@v8
        with:
          pattern: emulated-*
          path: measured
          merge-multiple: true
      - run: |
          jq -s '.[0] + { subjects: map(.subjects[]) }' measured/*.json >clox.claims.json
      - uses: Kinflou/langsframew/.github/actions/publish-report@v0.20.1
        with:
          reports: clox.claims.json
          merge: true
```


## Keep it from blocking pull requests

- **Require a check that gets a machine.** Test the platform on a runner that is
  easier to get, such as an Intel Mac for macOS, and the scarce one on a
  schedule. A problem that only the scarce one has is then found later, so
  decide whether that is acceptable.
- **Rename the required check in the same step.** A check is required by name,
  and the runner is often part of it. While the old name is required, no pull
  request can be merged.
- **Leave it out of what is built often.** If a build of every push packages
  each platform and needs them all, one missing machine stops it. Build the
  scarce platform for releases and dry runs only.


## What the site shows

A claims column that wasn't measured stays as it was, marked with the commit it
measured. It catches up at the next run that gets a machine. The run itself is
still red.


## A case: Comline, December 2026

From 10 to 23 December, 104 of the 382 macOS jobs of Comline's Rust runtime
never got a machine. None of its 2,018 Linux and Windows jobs had that problem.

| What it stopped | What changed |
|---|---|
| One job published the claims of all 14 targets. In 5 of 20 runs on `main` it published none. | The four native targets each publish on their own, and the ten emulated on x86_64 Linux together. |
| Pull requests couldn't be merged without their macOS check. | They are tested on Intel Macs. Apple silicon is tested after the merge or once a week, depending on the repository. |
| A development build of the VS Code extension failed for want of one package of six. | Development builds leave macOS out. Releases and dry runs still build it. |

On 28 December the runtime's Apple silicon job got no machine, and neither did
its second attempt. The other 13 targets were published, and its column stayed
at the commit before.

An Intel Mac is easier to get, not certain: on 27 December one of those jobs got
none either.
