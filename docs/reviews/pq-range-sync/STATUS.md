# Current PQ range-sync status

The merged ff839e84 network produces and finalizes private PQ/8288 blocks, but a
fresh observer stops at slot 20. Debug logs identify the subsequent range-sync
envelope error as `VerifyingVersionedHashes(DecodingTransaction("unexpected tx type"))`.
The node consequently penalizes an honest peer and loses its only connection.

The range path correctly retains full local payload verification. Its transaction
blob-hash parser, however, accepts Frame type 0x06 only for historical Heze/Pq enum
variants. The new HezeCurrent/Eip8483Current/PqCurrent profiles fall into Alloy's
ordinary transaction decoder, which cannot decode the experimental type.
Gossip's block-hash-only precheck explains why the two live producers did not
expose this defect. Keep all root vectors and validation stages unchanged.

The fix and verification are in progress. No observer success is claimed yet.
