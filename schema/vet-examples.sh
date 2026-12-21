#!/bin/sh
# Vets each example in the docs that names its JSON Schema (a
# `# yaml-language-server: $schema=…` line, or a `"$schema"` key) against that
# schema's CUE definition.
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Each fenced YAML or JSON block, unindented, without `//` comment lines.
for doc in $(git ls-files '*.md'); do
	awk -v dir="$tmp" -v doc="$doc" '
		BEGIN { name = doc; gsub("/", "_", name) }
		/^ *```(yaml|json)$/ { n++; match($0, /^ */); pad = RLENGTH; out = dir "/" name "-" n "." substr($0, pad + 4); next }
		/^ *```/ { out = ""; next }
		out && $0 !~ /^ *\/\// { print substr($0, pad + 1) > out }
	' "$doc"
done

status=0
count=0
for f in "$tmp"/*; do
	[ -e "$f" ] || continue
	schema=$(grep -o 'schema/[a-z]*/[a-z-]*\.schema\.json' "$f" | head -n 1)
	[ -n "$schema" ] || continue
	dir=$(dirname "$schema")
	case $(basename "$schema" .schema.json) in
	sources) def=Sources ;;
	catalog) def=Catalog ;;
	catalog-json) def=CatalogJSON ;;
	bench-ledger) def=BenchLedger ;;
	conformance-ledger) def=ConformanceLedger ;;
	claims) def=Claims ;;
	*) echo "$(basename "$f"): no definition for $schema" >&2; status=1; continue ;;
	esac
	count=$((count + 1))
	cue vet -c -d "#$def" "./$dir" "$f" || { echo "^ $(basename "$f") (#$def)" >&2; status=1; }
done
echo "$count examples vetted"
exit $status
