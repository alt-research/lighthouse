// Run from the pinned ETH2030 pkg module with an explicitly selected upstream
// transaction-hash revision. This does not authorize or execute its proofs.
package main

import (
	"bytes"
	"encoding/hex"
	"encoding/json"
	"flag"
	"fmt"
	"os"
	"strings"

	"github.com/eth2030/eth2030/core/types"
	gethtypes "github.com/ethereum/go-ethereum/core/types"
	"github.com/ethereum/go-ethereum/trie"
)

type wireList [][]byte

func (txs wireList) Len() int                             { return len(txs) }
func (txs wireList) EncodeIndex(i int, out *bytes.Buffer) { out.Write(txs[i]) }

func run() error {
	input := flag.String("in", "", "pinned upstream transaction hash vectors")
	output := flag.String("out", "", "CL fixture output")
	revision := flag.String("revision", types.ProofClaimsRevision, "exact supported PROOF claims revision")
	flag.Parse()
	if !types.IsProofClaimsRevision(*revision) {
		return fmt.Errorf("unsupported revision: %s", *revision)
	}
	data, err := os.ReadFile(*input)
	if err != nil {
		return err
	}
	var vectors []struct {
		Name string `json:"name"`
		Raw  string `json:"rawTransaction"`
		Hash string `json:"txHash"`
	}
	if err := json.Unmarshal(data, &vectors); err != nil {
		return err
	}
	type vector struct {
		Name  string   `json:"name"`
		Raw   string   `json:"raw_transaction"`
		Hash  string   `json:"identifying_hash"`
		Blobs []string `json:"blob_versioned_hashes"`
		Root  string   `json:"transaction_trie_root"`
	}
	result := struct {
		Revision string   `json:"revision"`
		Source   string   `json:"source"`
		Cases    []vector `json:"cases"`
	}{Revision: *revision, Source: "https://github.com/lightclient/EIPs/blob/" + *revision + "/assets/eip-8141/transaction-hash-vectors.json"}
	for _, v := range vectors {
		raw, err := hex.DecodeString(strings.TrimPrefix(v.Raw, "0x"))
		if err != nil {
			return err
		}
		tx, err := types.DecodeProofClaimsAtRevision(raw, *revision)
		if err != nil {
			return err
		}
		encoded, err := tx.Encode()
		if err != nil {
			return err
		}
		if !bytes.Equal(raw, encoded) {
			return fmt.Errorf("%s: raw encoding differs", v.Name)
		}
		hash, err := tx.IdentifyingHash()
		if err != nil {
			return err
		}
		if hash.Hex() != v.Hash {
			return fmt.Errorf("%s: upstream identifying hash differs", v.Name)
		}
		blobs := make([]string, len(tx.BlobVersionedHashes))
		for i, blob := range tx.BlobVersionedHashes {
			blobs[i] = blob.Hex()
		}
		root := gethtypes.DeriveSha(wireList{raw}, trie.NewStackTrie(nil))
		result.Cases = append(result.Cases, vector{v.Name, v.Raw, v.Hash, blobs, root.Hex()})
	}
	encoded, err := json.MarshalIndent(result, "", "  ")
	if err != nil {
		return err
	}
	return os.WriteFile(*output, append(encoded, '\n'), 0644)
}

func main() {
	if err := run(); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}
