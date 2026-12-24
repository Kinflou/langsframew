package inputs

import "list"

// `sources.yaml` (DATA.md "Inputs").
#Sources: {
	site?: {
		title?: #Text
	}
	project: [...#Project]
	matrix: [...#Matrix]
	repo: [...#Repo]
	source: [...#Source]
	component: [...#Component]
	comparison: [...#Comparison]

	// What JSON Schema can't say: each name another entry declares, `true`
	// when it does. Checked beside the entries, not on them, so a source's
	// kind is settled first.
	_refs: {
		for p in project {"project \(p.id)": repo: true & list.Contains(_ids.repos, p.repo)}
		for m in matrix {"matrix \(m.id)": project: true & list.Contains(_ids.projects, m.project)}
		for s in source {
			"source \(s.id)": {
				repo: true & list.Contains(_ids.repos, s.repo)
				if s.locate.repo != _|_ {
					locate: true & list.Contains(_ids.repos, s.locate.repo)
				}
				if s.kind == "conformance" {
					matrix: true & list.Contains(_ids.matrices, s.matrix)
				}
				if s.evidence.fuzz != _|_ {
					evidence_fuzz: true & list.Contains(_ids.fuzzers, s.evidence.fuzz)
				}
				if s.evidence.bench != _|_ {
					evidence_bench: true & list.Contains(_ids.benches, s.evidence.bench)
				}
			}
		}
		for c in comparison {
			"comparison \(c.id)": {
				let sides = [c.against, for s in c.sources {s}]
				for i, s in sides {
					"side \(i)": true & list.Contains(list.Concat([_ids.benches, _ids.sizes, _ids.compiles]), s.source)
				}

				// Of one kind: benchmarks, sizes or compile times.
				let size = list.Contains(_ids.sizes, c.against.source)
				let compile = list.Contains(_ids.compiles, c.against.source)
				one_kind: true & and([for s in sides {
					list.Contains(_ids.sizes, s.source) == size && list.Contains(_ids.compiles, s.source) == compile
				}])

				// What each is called, and the benchmarks each is.
				names: [for s in sides {
					[if s.name != _|_ {s.name}, for x in source if x.id == s.source {x.title}][0]
				}] & list.UniqueItems()
				benchmarks: [for s in sides {[
					s.source,
					[if s.metric != _|_ {s.metric}, if size {"bytes"}, if compile {"seconds@github-hosted"}, "instructions"][0],
					[if s.keys != _|_ {s.keys}, ""][0],
				]}] & list.UniqueItems()
			}
		}
		for c in component {
			"component \(c.id)": {
				if c.project != _|_ {
					project: true & list.Contains(_ids.projects, c.project)
				}
				for k, _ in c.match {
					"match \(k)": true & list.Contains(_ids.sources, k)
				}
			}
		}
	}

	// Each list's ids, which are distinct.
	_ids: {
		repos: [for r in repo {r.name}] & list.UniqueItems()
		projects: [for p in project {p.id}] & list.UniqueItems()
		matrices: [for m in matrix {m.id}] & list.UniqueItems()
		sources: [for s in source {s.id}] & list.UniqueItems()
		components: [for c in component {c.id}] & list.UniqueItems()
		benches: [for s in source if s.kind == "bench" {s.id}]
		comparisons: [for c in comparison {c.id}] & list.UniqueItems()
		fuzzers: [for s in source if s.kind == "fuzz" {s.id}]
		sizes: [for s in source if s.kind == "size" {s.id}]
		compiles: [for s in source if s.kind == "compile" {s.id}]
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

// One variant per kind, each closed, so the JSON Schema can say which
// fields a kind has.
#Source: #CiSource | #BenchSource | #ConformanceSource | #ReportSource

#CiSource: {
	_source
	kind!: "ci"
}

#BenchSource: {
	_reported
	kind!: "bench"
	// DATA.md "Ledgers"
	ledger?: string
}

#ConformanceSource: {
	_reported
	kind!: "conformance"
	// DATA.md "Ledgers"
	ledger?: string
	matrix!: string
	// Its own catalog, a path in its project's repo.
	features?: #Text
	// DATA.md "Evidence"
	evidence?: {
		fuzz?:  string
		bench?: string
	}
}

#ReportSource: {
	_reported
	kind!: "fuzz" | "size" | "compile" | "coverage"
}

_source: {
	id!:    #Id
	title!: string
	repo!:  string
}

// A source read from a report on a branch.
_reported: {
	_source
	branch!: string
	path!:   string
	// Where a key's file is (DATA.md "Locations").
	locate?: {
		path!: #Text
		repo?: string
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

// Benchmarks of the same work, sizes of the same artifacts, or compile times of
// the same code, compared (DATA.md "Comparisons").
#Comparison: {
	// Its page's address: `/ratio/<kind>/<id>/`, its sources' kind and this.
	id!:    #Id
	title!: #Text

	// What to know when reading its ratios.
	note?: string | null

	// The reference: the ratios are over its numbers.
	against!: #Side
	sources!: [#Side, ...#Side]
}

// One side of a comparison. No two have the same name, or the same benchmarks.
#Side: {
	// A bench, size or compile source, of the same kind for every side.
	source!: string
	// What to call it; default: the source's title.
	name?: #Text
	// Default: "instructions", "bytes" of a size source, or
	// "seconds@github-hosted" of a compile source. A target's is
	// `<metric>@<target>`.
	metric?: #Text
	// Which of its keys; default: every one. `*` stands for text within a
	// `/` segment, at most one to each, and `**` for one or more whole ones,
	// once: the sides are matched by what they stand for.
	keys?: =~"\\*" & =~"^([^*/]*(\\*[^*/]*)?/)*([^*/]*(\\*[^*/]*)?|\\*\\*)(/[^*/]*(\\*[^*/]*)?)*$"
}
