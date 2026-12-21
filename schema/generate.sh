#!/bin/sh
# Writes the JSON Schemas, for editors, from the CUE definitions. CI checks
# they're current: run this after changing a definition.
set -eu
cd "$(dirname "$0")"
gen() { cue def --out jsonschema -e "#$2" "./$1" >"$1/$3.schema.json"; }
gen inputs Sources sources
gen inputs Catalog catalog
gen inputs CatalogJSON catalog-json
gen inputs BenchLedger bench-ledger
gen inputs ConformanceLedger conformance-ledger
gen reports Claims claims
