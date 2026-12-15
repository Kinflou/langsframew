#!/usr/bin/env bash
# Puts langsframew on PATH for the action's later steps: the release binary
# for the action's crate version, checked against its .sha256, or a build
# from the action's own checkout when there is none for this platform (an
# unreleased commit, another OS). A langsframew of the same version already
# on PATH is kept. It downloads with curl, or with gh and $GH_TOKEN where
# there is no curl (slim CI images).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/crates/langsframew/Cargo.toml" | head -n 1)"
if [ "$(langsframew --version 2>/dev/null)" = "langsframew $version" ]; then
  exit 0
fi
dir="$RUNNER_TEMP/langsframew-$version"
tmp="$(mktemp -d)"

download() {
  local target
  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
    Linux-aarch64) target=aarch64-unknown-linux-gnu ;;
    Darwin-arm64) target=aarch64-apple-darwin ;;
    *) return 1 ;;
  esac
  local name="langsframew-$version-$target.tar.gz"
  if command -v curl >/dev/null; then
    local url="https://github.com/Kinflou/langsframew/releases/download/v$version/$name"
    curl -fsSL --retry 3 -o "$tmp/$name" "$url" && curl -fsSL --retry 3 -o "$tmp/$name.sha256" "$url.sha256" || return 1
  else
    gh release download "v$version" -R Kinflou/langsframew -D "$tmp" -p "$name" -p "$name.sha256" || return 1
  fi
  # A checksum mismatch fails the step rather than falling back.
  (cd "$tmp" && if command -v sha256sum >/dev/null; then sha256sum -c "$name.sha256"; else shasum -a 256 -c "$name.sha256"; fi) || exit 1
  mkdir -p "$dir" && tar -xzf "$tmp/$name" -C "$dir"
  "$dir/langsframew" --version
}

build() {
  echo "langsframew $version: no release binary for $(uname -s)-$(uname -m), building it"
  (cd "$root" && rustup toolchain install && CARGO_TARGET_DIR="$tmp/target" \
    cargo install --locked --quiet --path crates/langsframew --root "$tmp/install") &&
    mkdir -p "$dir" && mv "$tmp/install/bin/langsframew" "$dir/"
}

[ -x "$dir/langsframew" ] || download || build
echo "$dir" >>"$GITHUB_PATH"
