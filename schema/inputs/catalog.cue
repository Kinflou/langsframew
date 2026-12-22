package inputs

import (
	"list"
	"strings"
)

// A catalog, `.yaml` (DATA.md "Catalogs").
#Catalog: {
	_catalog
	ladder: [...#Ladder]
	feature: [...#Feature]
	role?: [...#Role]
	_check: #check & {ladders: ladder, features: feature}
	if role != _|_ {
		_checkRoles: #checkRoles & {roles: role, features: feature}
	}
}

// A catalog, `.json`: its features under `features`.
#CatalogJSON: {
	_catalog

	// The JSON Schema editors check it against.
	"$schema"?: string
	ladder: [...#Ladder]
	features!: [...#Feature]
	role?: [...#Role]
	let fs = features
	_check: #check & {ladders: ladder, features: fs}
	if role != _|_ {
		_checkRoles: #checkRoles & {roles: role, features: fs}
	}
}

_catalog: {
	// The declared project it belongs to.
	project!: #Id
	// A file in the catalog's repo listing the suite's test ids, which
	// `tests` globs expand against.
	suite?: #Text
}

// What JSON Schema can't say: distinct ids, each feature's ladder and
// `requires` naming a declared ladder and one of its levels, its `parent`
// naming a feature whose id its own extends, and its `replaces` naming no id
// in the catalog (`true` when they do).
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
			if f.parent != _|_ {
				parent: true & list.Contains(_ids, f.parent) & strings.HasPrefix(f.id, f.parent+"/")
			}
			if f.replaces != _|_ {
				for r in f.replaces {
					"replaces \(r)": false & list.Contains(_ids, r)
				}
			}
		}
	}
}

// Of roles: distinct ids, exact features in the catalog, and each former id
// in one role's `replaces` and no longer a role.
#checkRoles: {
	roles: [...]
	features: [...]
	_features: [for f in features {f.id}]
	_ids: [for r in roles {r.id}] & list.UniqueItems()
	_former: [for r in roles if r.replaces != _|_ for old in r.replaces {old}] & list.UniqueItems()
	for old in _former {
		"replaces \(old)": false & list.Contains(_ids, old)
	}
	for r in roles for f in r.features if f !~ "[*?[]" {
		"role \(r.id): \(f)": true & list.Contains(_features, f)
	}
}

// A kind of implementation, and the features it answers for (DATA.md
// "Roles").
#Role: {
	id!:          #Text
	title?:       string
	description?: string | null
	// Ids, and globs over the catalog's; a feature brings its parts.
	features!: [#Text, ...#Text]
	// The ids it had before, none of them still a role.
	replaces?: [#Text, ...#Text] & list.UniqueItems()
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

	// The release of the project that added it, or `unreleased`.
	since?: #Text
	// The ids it had before, none of them still in the catalog: one for a
	// rename, the same one on each part of a split.
	replaces?: [#Text, ...#Text] & list.UniqueItems()

	// The feature it is a part of, whose id its own extends (`classes` for
	// `classes/inheritance`).
	parent?: #Text
	// A part the language lets an implementation leave out; it doesn't decide
	// its parent's verdict.
	optional?: bool
	if (optional & true) != _|_ {parent!: _}
}
