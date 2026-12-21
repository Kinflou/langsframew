package schema

import "list"

// A catalog, `.yaml` or `.toml` (DATA.md "Catalogs").
#Catalog: {
	#catalog
	feature: [...#Feature]
	_features: feature
}

// A catalog, `.json`: its features under `features`.
#CatalogJSON: {
	#catalog
	features!: [...#Feature]
	_features: features
}

#catalog: {
	// The declared project it belongs to.
	project!: #Id
	// A file in the catalog's repo listing the suite's test ids, which
	// `tests` globs expand against.
	suite?: #Text
	ladder: [...#Ladder]

	_features: [...{
		ladder?:   or(_ladders)
		requires?: or(_levels[ladder])
	}]
	_ids: [for f in _features {f.id}] & list.UniqueItems()
	_levels: {for l in ladder {(l.id): l._ids}}
	_ladders: [for l in ladder {l.id}] & list.UniqueItems()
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
