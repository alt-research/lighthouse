# Native Frame payload commitments

The pinned EIP-8141 PROOF revision is
[`c7dc1a49`](https://github.com/lightclient/EIPs/blob/c7dc1a493dac3aa607ef9aea36e7bd38aff7c49a/EIPS/eip-8141.md).
Its payload has six fields: chain ID, nonce, sender, frames, fees and blob hashes.
The historical Frame draft had a seventh signature-list field. The fork's CL
extractor previously required that list and rejected current native PROOF bytes.

The extractor now recognizes both layouts in its existing Heze path and in the
PQ path for pairing with the experimental EL. Fees and blob hashes remain
strictly decoded; trailing data, extra fields and non-KZG hash versions fail.
This does not install verifiers, select an EL Frame profile or authorize proofs.
The EL remains responsible for transaction validity and explicit activation.
An official PQ/geth pair does not acquire Frame execution through this parser.

The five upstream raw transaction vectors are independently decoded and
byte-for-byte re-encoded by ETH2030 at PR #183 head
`6ad6eaf3775031433b082742b9356604040b8156`. Its identifying hashes must match
the upstream asset. Blob lists and raw-wire transaction trie roots are then
exported using the Go decoder and go-ethereum stack trie. Rust verifies the
same blob lists in payload validation and the same trie roots. In particular,
it never substitutes the c7 identifying hash for transaction trie bytes.
The vectors exercise wire/commitment interoperability, not proof authorization.

Regenerate from an ETH2030 checkout at that head:

```sh
cd "$ETH2030_DIR/pkg"
env -u GOROOT go run \
  "$LIGHTHOUSE_DIR/scripts/local_testnet/pq-devnet-2/export-frame-vectors.go" \
  -in "$ETH2030_DIR/specs/hegota/experiments/proof-hasclaim-native/transaction-hash-vectors.json" \
  -out "$LIGHTHOUSE_DIR/beacon_node/execution_layer/tests/testdata/proof-claims-c7dc1a49.json"
```

The five selected Rust versioned-hash tests pass, including upstream vectors,
historical Frame/4844 ordering and malformed old/current wire bytes. This is
not a paired-client network run, independent finality, or qualification of a
combined latest-PROOF/EIP-8288 stripped transport.
