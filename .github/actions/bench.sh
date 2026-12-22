#!/usr/bin/env bash
# Benches the checkout in the current directory and writes its bench report
# to $1 (`langsframew report rust-bench`), for report-rust-bench and
# gate-rust-bench: each Gungraun target in $TARGETS (`<package> <bench>` per
# line), with its summaries in $GUNGRAUN_HOME, then $WALL_TIME, a command
# that benches wall time with Criterion into $CRITERION_HOME, when it's set.
# With `--known`, it skips the targets the checkout's `cargo metadata`
# doesn't list (a base from before they were added), and when that leaves
# none it writes no report.
set -euo pipefail

output="$1"
known=""
if [ "${2-}" = --known ]; then
  known="$(langsframew report rust-bench-targets)"
fi

benched=0
while read -r package bench extra; do
  case "$package" in '' | '#'*) continue ;; esac
  if [ -z "$bench" ] || [ -n "$extra" ]; then
    echo "::error::targets: each line is \`<package> <bench>\`, not \`$package $bench $extra\`"
    exit 1
  fi
  if [ "${2-}" = --known ] && ! grep -qxF "$package $bench" <<<"$known"; then
    echo "$package --bench $bench isn't in this checkout: skipped"
    continue
  fi

  echo "::group::$package --bench $bench"
  cargo bench -p "$package" --bench "$bench" -- --save-summary=json
  echo "::endgroup::"
  benched=$((benched + 1))
done <<<"$TARGETS"

if [ "$benched" = 0 ]; then
  if [ "${2-}" = --known ]; then
    echo "None of the targets is in this checkout: no report."
    exit 0
  fi
  echo "::error::targets: none given"
  exit 1
fi

args=(--gungraun "$GUNGRAUN_HOME" --toolchain "$(rustc --version)" --output "$output")
if [ -n "${WALL_TIME-}" ]; then
  echo "::group::Wall time"
  eval "$WALL_TIME"
  echo "::endgroup::"
  args+=(--criterion "$CRITERION_HOME" --runner "$RUNNER_LABEL")
fi
langsframew report rust-bench "${args[@]}"
