// The hand-written inputs (DATA.md): the sources file, catalogs and ledgers.
// The collector is the authority; these catch mistakes before it runs, and
// reject keys it would ignore.
//
//   cue vet -c -d '#Sources' ./schema/inputs sources.yaml
//   cue vet -c -d '#Catalog' ./schema/inputs catalog.yaml
//   cue vet -c -d '#BenchLedger' ./schema/inputs accepted-regressions.yaml
//   cue vet -c -d '#ConformanceLedger' ./schema/inputs ledger.yaml
package inputs

// Project, matrix, source and component ids.
#Id: =~"^[a-z0-9-]+$"

#Text: string & !=""
