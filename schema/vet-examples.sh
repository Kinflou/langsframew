#!/bin/sh
# Vets each example in the docs that names its JSON Schema (a `# $schema: …`
# line, or a `"$schema"` key) against that schema's CUE definition.
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Each fenced YAML or JSON block, unindented, without `//` comment lines.
for doc in $(git ls-files '*.md'); do
	awk -v dir="$tmp" -v doc="$doc" '
		BEGIN { name = doc; gsub("/", "_", name) }
		/^ *``` ?(yaml|json)$/ { n++; match($0, /^ */); pad = RLENGTH; out = dir "/" name "-" n "." substr($0, length($0) - 3); next }
		/^ *```/ { out = ""; next }
		out && $0 !~ /^ *\/\// { print substr($0, pad + 1) > out }
	' "$doc"
done

status=0
count=0
for f in "$tmp"/*; do
	[ -e "$f" ] || continue
	# A schema's URL is langsframew/schema/<name>.json (docs.yml serves them).
	name=$(grep -o 'langsframew/schema/[a-z-]*\.json' "$f" | head -n 1)
	[ -n "$name" ] || continue
	case $(basename "$name" .json) in
	sources) def=inputs/Sources ;;
	catalog) def=inputs/Catalog ;;
	catalog-json) def=inputs/CatalogJSON ;;
	bench-ledger) def=inputs/BenchLedger ;;
	conformance-ledger) def=inputs/ConformanceLedger ;;
	claims) def=reports/Claims ;;
	*) echo "$(basename "$f"): no definition for $name" >&2; status=1; continue ;;
	esac
	count=$((count + 1))
	cue vet -c -d "#${def#*/}" "./schema/${def%/*}" "$f" || { echo "^ $(basename "$f") (#${def#*/})" >&2; status=1; }
done
echo "$count examples vetted"
exit $status
