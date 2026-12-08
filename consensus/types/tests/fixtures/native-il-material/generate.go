// Run from the maintained ETH2030 pkg module. Structural RLP vectors only: the
// nonempty proof is deliberately opaque and is NOT a cryptographic fixture.
package main

import (
	"encoding/hex"
	"encoding/json"
	"github.com/eth2030/eth2030/core/dependency8288"
	"github.com/eth2030/eth2030/core/types"
	"math/big"
	"os"
)

func data(b []byte) string { return "0x" + hex.EncodeToString(b) }
func main() {
	var out []any
	empty, _ := dependency8288.DependenciesHash(nil)
	for _, nonempty := range []bool{false, true} {
		m := dependency8288.InclusionMaterial{Transactions: [][]byte{}, DependenciesHash: empty, Proof: []byte{}}
		if nonempty {
			dep := types.FrameDependency8288{Scheme: 0x10, DataHash: types.Hash{31: 2}, VerificationKeyHash: types.Hash{31: 1}}
			tx := types.NewFrameTransactionProof8250(&types.FrameTx8250Delta{ChainID: big.NewInt(1337), Sender: types.Address{19: 1}, NonceSeq: 7, Frames: []types.Frame8141{{Mode: 5, Data: dep.Bytes(), Limits: types.FrameGasLimits{Execution: 3000}}, {Mode: 1, Flags: 3, Limits: types.FrameGasLimits{Execution: 10000}}}, Fees: types.FrameFeeBudget{MaxFee: big.NewInt(1000000000)}})
			if err := tx.BindProofClaimsAtRevision(types.LatestProofClaimsRevision); err != nil {
				panic(err)
			}
			wire, err := tx.EncodeRLP()
			if err != nil {
				panic(err)
			}
			m.Transactions = [][]byte{wire, wire}
			m.DependenciesHash, _ = dependency8288.DependenciesHash([]types.FrameDependency8288{dep})
			m.Proof = []byte{1, 2, 3}
		}
		raw, err := dependency8288.EncodeInclusionMaterial(m)
		if err != nil {
			panic(err)
		}
		txs := []string{}
		for _, w := range m.Transactions {
			txs = append(txs, data(w))
		}
		out = append(out, map[string]any{"material": data(raw), "transactions": txs, "deps_hash": m.DependenciesHash.Hex(), "proof": data(m.Proof)})
	}
	e := json.NewEncoder(os.Stdout)
	e.SetIndent("", "  ")
	if err := e.Encode(out); err != nil {
		panic(err)
	}
}
