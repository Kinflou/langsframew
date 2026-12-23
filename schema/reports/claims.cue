package reports

// A claims report, `<name>.claims.json` (DATA.md "conformance").
#Claims: {
	// The JSON Schema editors check it against.
	"$schema"?: string
	format?:    1
	commit?:    string
	run?:       string
	toolchain?: string
	// The release of the project the claims were checked against, or
	// `unreleased` (DATA.md "Catalog versions"). A subject's `against` axis
	// overrides it.
	against?: string & !=""
	sources?: #Sources
	subjects!: [...#Subject]
}

// An implementation; its column is its `name`, then its `axes` in key order:
// `clox[target=x86_64-unknown-linux-gnu]`.
#Subject: {
	name!: string & !="" & !~"/"
	axes?: [=~"^[^/]*$"]: string & !~"/"
	// The catalog's role it fills: features outside it don't apply (DATA.md
	// "Roles"). Without one, it answers for every feature.
	role?: string & !=""
	// The commit it measured, when it isn't the report's: `publish --merge`
	// keeps a column until a newer one replaces it.
	commit?: string & !=""
	// Feature id → what the implementation claims for it.
	claims?: [string]: #Claim
}

#Claim: {
	state!: "supported" | "partial" | "ignored" | "unsupported"
	// A level of the feature's ladder (DATA.md "Catalogs").
	level?: string & !=""
	// Test ids (DATA.md "Verdicts").
	proven_by?: [...string]
	failing?: [...string]
	// Keys of the source's `evidence.fuzz` and `evidence.bench` sources
	// (DATA.md "Evidence").
	fuzzed_by?: [...string]
	benched_by?: [...string]
	note?: string
	// An issue or pull request.
	tracking?: string
}
