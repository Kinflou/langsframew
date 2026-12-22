package inputs

// A bench source's ledger, `accepted-regressions.yaml` (DATA.md "Ledgers"):
// the gated metrics' limits, and the growths beyond them that its CI gate let
// through.
#BenchLedger: {
	// Each gated metric's limit, in percent. Without it, the source has no steps.
	limits?: {[string]: number & >=0}
	accepted: [...{
		pr!:          int
		bench!:       string
		metric!:      #Text
		max_percent?: number
		reason?:      string
	}]
	removed: [...{
		pr!:         int
		bench!:      string
		renamed_to?: #Text
		reason?:     string
	}]
}

// A conformance source's ledger: acknowledged regressions and weakened claims.
#ConformanceLedger: {
	// Anchored by one of `pr` or `commit`.
	acknowledged: [...{_acknowledged, pr!: int} | {_acknowledged, commit!: string}]
}

_acknowledged: {
	subject!: string
	feature!: string
	reason?:  string
}
