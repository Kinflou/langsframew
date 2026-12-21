package schema

import "list"

// `sources.yaml` (DATA.md "Inputs").
#Sources: {
	site?: {
		title?: #Text
		// The bench source the ratio page compares against.
		baseline?: {
			source!: or(_ids.benches)
			name?:   string
		}
	}
	project: [...#Project & {repo!: or(_ids.repos)}]
	matrix: [...#Matrix & {project!: or(_ids.projects)}]
	repo: [...#Repo]
	source: [...#Source & {
		kind!: _
		repo!: or(_ids.repos)
		if kind == "conformance" {
			matrix!: or(_ids.matrices)
			evidence?: {
				fuzz?:  or(_ids.fuzzers)
				bench?: or(_ids.benches)
			}
		}
		if kind != "ci" {
			locate?: repo?: or(_ids.repos)
		}
	}]
	component: [...#Component & {
		project?: or(_ids.projects)
		match!: [or(_ids.sources)]: _
	}]

	// Each list's ids, which are distinct.
	_ids: {
		repos: [for r in repo {r.name}] & list.UniqueItems()
		projects: [for p in project {p.id}] & list.UniqueItems()
		matrices: [for m in matrix {m.id}] & list.UniqueItems()
		sources: [for s in source {s.id}] & list.UniqueItems()
		components: [for c in component {c.id}] & list.UniqueItems()
		benches: [for s in source if s.kind == "bench" {s.id}]
		fuzzers: [for s in source if s.kind == "fuzz" {s.id}]
	}
}

#Repo: {
	name!:           string
	url!:            string
	default_branch!: string
	// A release tag; the named group `version` is the release's version.
	tag!: =~"\\(\\?P<version>"
}

// What the rest describes (DATA.md "Projects").
#Project: {
	id!:          #Id
	title?:       #Text
	description?: string | null
	repo!:        string
	// Its catalog, a path in `repo`.
	catalog?: #Text
}

#Matrix: {
	id!:          #Id
	description?: string | null
	project!:     string
}

#Kind: "bench" | "fuzz" | "conformance" | "size" | "compile" | "coverage" | "ci"

#Source: {
	id!:    #Id
	kind!:  #Kind
	title!: string
	repo!:  string
	if kind != "ci" {
		branch!: string
		path!:   string
		// Where a key's file is (DATA.md "Locations").
		locate?: {
			path!: #Text
			repo?: string
		}
	}
	if kind == "bench" || kind == "conformance" {
		// DATA.md "Ledgers"
		ledger?: string
	}
	if kind == "conformance" {
		matrix!: string
		// Its own catalog, a path in its project's repo.
		features?: #Text
		// DATA.md "Evidence"
		evidence?: {
			fuzz?:  string
			bench?: string
		}
	}
}

// A binary or library (DATA.md "Components").
#Component: {
	id!:          #Id
	title?:       #Text
	type!:        "binary" | "library"
	description?: string | null
	project?:     string
	// Source id → patterns over its keys.
	match!: [string]: [#Text, ...#Text]
}
