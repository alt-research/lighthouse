#!/usr/bin/env python3
"""Generate EIP-8529 codec/commitment vectors with the independent Python spec.

Requires consensus-specs 66f143ec and its generated mainnet/minimal PQ modules.
The proof bytes are deterministic codec inputs, not valid aggregate STARKs.
"""

import argparse
import hashlib
import importlib
import json
from pathlib import Path

from ssz.bitfields import BitVector
from ssz.byte_arrays import ByteList
from ssz.collections import List, Vector
from ssz.container import Container
from ssz.uint import Uint8
import snappy

EIP_REVISION = "562417d2886dd49c24baaf282775f8cdc0d768b1"
CONSENSUS_REVISION = "66f143ec87da07452e3059b0954584014043125e"
TOTAL = 64
MAX_PROOF = 1 << 20
MAX_CHUNK = MAX_PROOF // TOTAL


def sha(data):
    return hashlib.sha256(bytes(data)).digest()


def hex0(data):
    return "0x" + bytes(data).hex()


def proof_bytes(length):
    return bytes((i * 17 + 3) % 251 for i in range(length))


def chunk_tree(proof):
    size = (len(proof) + TOTAL - 1) // TOTAL
    chunks = [proof[i * size : (i + 1) * size] for i in range(TOTAL)]
    levels = [[sha(chunk) for chunk in chunks]]
    while len(levels[-1]) > 1:
        old = levels[-1]
        levels.append([sha(old[i] + old[i + 1]) for i in range(0, len(old), 2)])
    branches = [[levels[d][(i >> d) ^ 1] for d in range(6)] for i in range(TOTAL)]
    return chunks, levels[-1][0], branches


def generate(preset, spec_root):
    spec = importlib.import_module(f"eth_consensus_specs.pq.{preset}")
    if not Path(spec.__file__).resolve().is_relative_to(spec_root.resolve()):
        raise RuntimeError("Python loaded a different consensus checkout")
    if int(spec.MAX_STARK_PROOF_SIZE) != MAX_PROOF:
        raise RuntimeError("Unexpected selected PQ proof limit")

    class AggregateHeader(Container):
        aggregator_index: spec.ValidatorIndex
        aggregate: spec.Attestation
        proof_chunks_root: spec.Root

    class SignedAggregateHeader(Container):
        message: AggregateHeader
        signature: spec.XMSSSignature

    class ChunkData(ByteList):
        LIMIT = MAX_CHUNK

    class ChunkBranch(Vector[spec.Root]):
        LENGTH = 6

    class ProofRoots(Vector[spec.Root]):
        LENGTH = TOTAL

    class ChunkBitmap(BitVector):
        LENGTH = TOTAL

    class ProofChunk(Container):
        index: Uint8
        chunk: ChunkData
        chunk_inclusion_proof: ChunkBranch

    class AggregateId(Container):
        slot: spec.Slot
        aggregator_index: spec.ValidatorIndex
        header_root: spec.Root

    class Metadata(Container):
        have: ChunkBitmap
        request: ChunkBitmap

    class HeaderList(List[SignedAggregateHeader]):
        LIMIT = 1

    class AggregatePiece(Container):
        signed_header: HeaderList
        chunk: ProofChunk

    def chunk_value(index, chunks, branches):
        return ProofChunk(index=index, chunk=ChunkData(data=chunks[index]),
                          chunk_inclusion_proof=ChunkBranch(data=[spec.Root(x) for x in branches[index]]))

    cases = []
    for length in [0, 1, 63, 64, 65, 200_000, MAX_PROOF]:
        proof = proof_bytes(length)
        chunks, root, branches = chunk_tree(proof)
        assert bytes(ProofRoots(data=[spec.Root(sha(chunk)) for chunk in chunks]).hash_tree_root()) == root
        cases.append({
            "length": length,
            "proof_sha256": hex0(sha(proof)),
            "root": hex0(root),
            "chunk_lengths": [len(chunk) for chunk in chunks],
            "chunk_hashes": [hex0(sha(chunk)) for chunk in chunks],
            "branches": [
                {"index": i, "siblings": [hex0(x) for x in branches[i]],
                 "ssz_sha256": hex0(sha(chunk_value(i, chunks, branches).encode_bytes()))}
                for i in [0, 31, 63]
            ],
        })

    headers = []
    max_committees = int(spec.MAX_COMMITTEES_PER_SLOT_PQ)
    max_attesters = int(spec.MAX_VALIDATORS_PER_COMMITTEE) * max_committees
    for bit_count in sorted({min(8, max_attesters), min(2048, max_attesters), max_attesters}):
        length = MAX_PROOF if bit_count == max_attesters else 65
        chunks, root, branches = chunk_tree(proof_bytes(length))
        attestation = spec.Attestation(
            aggregation_bits=spec.AggregationBits(data=[True] * bit_count),
            data=spec.AttestationData(
                slot=64, index=0, beacon_block_root=b"\x11" * 32,
                source=spec.Checkpoint(epoch=0, root=b"\x22" * 32),
                target=spec.Checkpoint(epoch=64 // int(spec.SLOTS_PER_EPOCH), root=b"\x33" * 32),
            ),
            committee_bits=spec.CommitteeBits(data=[True] * max_committees),
        )
        header = AggregateHeader(aggregator_index=7, aggregate=attestation, proof_chunks_root=root)
        signed = SignedAggregateHeader(message=header, signature=spec.XMSSSignature(b"\x00" * 2404))
        aggregate_id = AggregateId(slot=64, aggregator_index=7, header_root=header.hash_tree_root())
        metadata = Metadata(have=ChunkBitmap(data=[i in [0, 31, 63] for i in range(TOTAL)]),
                            request=ChunkBitmap(data=[i == 1 for i in range(TOTAL)]))
        piece = AggregatePiece(signed_header=HeaderList(data=[signed]), chunk=chunk_value(0, chunks, branches))
        wire = piece.encode_bytes()
        headers.append({
            "bit_count": bit_count, "proof_length": length,
            "header_ssz": hex0(header.encode_bytes()), "header_root": hex0(header.hash_tree_root()),
            "signing_root": hex0(spec.compute_signing_root(header, b"\xaa" * 32)),
            "signed_header_ssz": hex0(signed.encode_bytes()),
            "aggregate_id_ssz": hex0(aggregate_id.encode_bytes()),
            "metadata_ssz": hex0(metadata.encode_bytes()),
            "piece_ssz_sha256": hex0(sha(wire)),
            "piece_snappy": hex0(snappy.compress(wire)), "piece_length": len(wire),
        })
    if preset == "mainnet":
        assert len(bytes.fromhex(headers[-1]["signed_header_ssz"][2:])) == 6683
        assert headers[-1]["piece_length"] == 23276
    return {"preset": preset, "proofs": cases, "headers": headers,
            "gossip_validity": "codec-only; multi-committee headers and empty signatures are not valid gossip",
            "generated_spec_sha256": hex0(sha(Path(spec.__file__).read_bytes()))}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--spec-root", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    result = {"eip_revision": EIP_REVISION, "consensus_revision": CONSENSUS_REVISION,
              "pattern": "byte[i] = (i * 17 + 3) % 251",
              "proofs_are_real_starks": False,
              "presets": [generate(p, args.spec_root) for p in ["mainnet", "minimal"]]}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    main()
