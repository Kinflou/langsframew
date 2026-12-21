// The hand-written inputs (DATA.md): the sources file, catalogs and ledgers.
// The collector is the authority; these catch mistakes before it runs, and
// reject keys it would ignore.
//
//   cue vet -c -d '#Sources' ./schema sources.yaml
//   cue vet -c -d '#Catalog' ./schema catalog.yaml
//   cue vet -c -d '#BenchLedger' ./schema accepted-regressions.yaml
//   cue vet -c -d '#ConformanceLedger' ./schema ledger.yaml
package schema

// Project, matrix, source and component ids.
#Id: =~"^[a-z0-9-]+$"

#Text: string & !=""
