package inputs

// A bench source's ledger, `accepted-regressions.yaml` (DATA.md "Ledgers"):
// the instruction-count growths its CI gate let through.
#BenchLedger: {
	accepted: [...{
		pr!:          int
		bench!:       string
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
