#!/usr/bin/env bash
# Benches the checkout in the current directory and writes its bench report
# to $1 (`langsframew report rust-bench`), for report-rust-bench and
# gate-rust-bench: each Gungraun target in $TARGETS (`<package> <bench>` per
# line), with its summaries in $GUNGRAUN_HOME, then $WALL_TIME, a command
# that benches wall time with Criterion into $CRITERION_HOME, when it's set.
# The counts are $BUILT_FOR's, when that's set.
# With `--known`, it skips the targets the checkout's `cargo metadata`
# doesn't list (a base from before they were added), and when that leaves
# none, or the checkout doesn't use Gungraun, it writes no report.
set -euo pipefail

output="$1"
known=""
if [ "${2-}" = --known ]; then
  known="$(langsframew report rust-bench-targets)"
fi

# The runner must be the version of the checkout's `gungraun`: the one on PATH
# if it is, else one cargo installs (from outside the checkout, whose toolchain
# may be too old to build it). A checkout without Gungraun can only be a base
# from before it.
runner="$(langsframew report rust-bench-runner)"
if [ -z "$runner" ]; then
  if [ "${2-}" = --known ]; then
    echo "This checkout doesn't use Gungraun: no report."
    exit 0
  fi
  echo "::error::targets: this checkout doesn't use Gungraun"
  exit 1
fi
if [ "$(gungraun-runner --version 2>/dev/null)" != "gungraun-runner $runner" ]; then
  root="$RUNNER_TEMP/langsframew-bench/runners/$runner"
  if [ ! -x "$root/bin/gungraun-runner" ]; then
    echo "::group::gungraun-runner $runner isn't on PATH: installing it"
    (cd "$RUNNER_TEMP" && env -u CARGO_TARGET_DIR cargo install --locked gungraun-runner --version "$runner" --root "$root")
    echo "::endgroup::"
  fi
  export PATH="$root/bin:$PATH"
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
if [ -n "${BUILT_FOR-}" ]; then
  args+=(--built-for "$BUILT_FOR")
fi
langsframew report rust-bench "${args[@]}"
