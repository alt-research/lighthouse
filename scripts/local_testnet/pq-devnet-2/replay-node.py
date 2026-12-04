#!/usr/bin/env python3
"""Independently replay the explicitly exported Rust PQ node-test sequence.

Install and generate consensus-specs at the revision below before running this
script. Do not disable XMSS or substitute the real prover for its reference
signature-concatenation backend: this sequence uses the latter by design.
"""

import argparse
import hashlib
import json
from pathlib import Path

from eth_consensus_specs.pq import minimal as spec
from eth_consensus_specs.utils import xmss

REVISION = "66f143ec87da07452e3059b0954584014043125e"
EXPECTED_FINAL_ROOT = "a205283b0e1090556c959d7001433d1d9bfd24405d6025074b2e78640feebecd"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if not xmss.xmss_active:
        raise RuntimeError("independent replay requires real XMSS verification")
    inputs = {}

    def read(name):
        data = (args.input / name).read_bytes()
        inputs[name] = hashlib.sha256(data).hexdigest()
        return data

    state = spec.BeaconState.decode_bytes(read("genesis.ssz"))
    rows = []
    for slot in range(1, 41):
        block = spec.SignedBeaconBlock.decode_bytes(read(f"block_{slot}.ssz"))
        if int(block.message.slot) != slot:
            raise ValueError(f"unexpected block slot at {slot}")
        spec.state_transition(state, block, validate_result=True)
        expected = spec.BeaconState.decode_bytes(read(f"state_{slot}.ssz"))
        actual_root = state.hash_tree_root().hex()
        if actual_root != expected.hash_tree_root().hex():
            raise ValueError(f"independent post-state mismatch at slot {slot}")
        rows.append({"slot": slot, "root": actual_root, "signature_and_state_valid": True})
    if rows[-1]["root"] != EXPECTED_FINAL_ROOT or int(state.finalized_checkpoint.epoch) != 3:
        raise ValueError("independent final root or finalized epoch differs")
    report = {
        "consensus_revision": REVISION,
        "xmss_active": True,
        "generated_spec_sha256": hashlib.sha256(Path(spec.__file__).read_bytes()).hexdigest(),
        "aggregate_backend": "spec reference signature concatenation",
        "execution_engine": "spec NoopExecutionEngine; block-only sequence, no envelopes",
        "inputs_sha256": inputs,
        "rows": rows,
        "finalized_epoch": int(state.finalized_checkpoint.epoch),
    }
    args.output.write_text(json.dumps(report, indent=2) + "\n")
    print(f"Verified {len(rows)} blocks; finalized epoch 3; root 0x{EXPECTED_FINAL_ROOT}")


if __name__ == "__main__":
    main()
