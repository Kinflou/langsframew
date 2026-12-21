package inputs

import "list"

// A catalog, `.yaml` or `.toml` (DATA.md "Catalogs").
#Catalog: {
	_catalog
	ladder: [...#Ladder]
	feature: [...#Feature]
	_check: #check & {ladders: ladder, features: feature}
}

// A catalog, `.json`: its features under `features`.
#CatalogJSON: {
	_catalog

	// The JSON Schema editors check it against.
	"$schema"?: string
	ladder: [...#Ladder]
	features!: [...#Feature]
	let fs = features
	_check: #check & {ladders: ladder, features: fs}
}

_catalog: {
	// The declared project it belongs to.
	project!: #Id
	// A file in the catalog's repo listing the suite's test ids, which
	// `tests` globs expand against.
	suite?: #Text
}

// What JSON Schema can't say: distinct ids, and each feature's ladder and
// `requires` naming a declared ladder and one of its levels (`true` when
// they do).
#check: {
	ladders: [...]
	features: [...]
	_ids: [for f in features {f.id}] & list.UniqueItems()
	_levels: {for l in ladders {(l.id): l._ids}}
	_ladders: [for l in ladders {l.id}] & list.UniqueItems()
	for f in features {
		"feature \(f.id)": {
			if f.ladder != _|_ {
				ladder: true & list.Contains(_ladders, f.ladder)
			}
			if f.requires != _|_ && _levels[f.ladder] != _|_ {
				requires: true & list.Contains(_levels[f.ladder], f.requires)
			}
		}
	}
}

#Ladder: {
	id!: string
	// Weakest first, distinct.
	levels!: [#Level, ...#Level]
	_ids: [for l in levels {[if (l & string) != _|_ {l}, l.id][0]}] & list.UniqueItems()
}

// A name, or a level checked against the claim's evidence (DATA.md
// "Evidence"): `within` is the evidence's greatest age in days.
#Level: string | {
	id!:     string
	by?:     "fuzz"
	within?: int & >0
	if within != _|_ {by!: _}
}

#Feature: {
	id!:          #Text
	title?:       string
	description?: string | null
	ladder?:      string
	// A level of its ladder.
	requires?: string
	if requires != _|_ {ladder!: _}

	// The tests that prove it: ids, and globs over the suite.
	tests?: [#Text, ...#Text]
}
