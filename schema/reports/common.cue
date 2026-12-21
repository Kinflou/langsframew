// The reports CI writes and sources read (DATA.md "Kinds"). The collector is
// the authority; these let a runner check its output.
//
//   cue vet -c -d '#Claims' ./schema/reports clox.claims.json
package reports

// Where each key's file is (DATA.md "Locations"): key → its location.
#Sources: [string]: {
	path!: string & !=""
	// `[first, last]`, 1-based and inclusive.
	span?: [int & >=1, int & >=1]
	repo?:   string & !=""
	commit?: string & !=""
}
