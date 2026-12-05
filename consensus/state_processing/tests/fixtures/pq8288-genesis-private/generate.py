"""Freeze private 8288 SSZ vectors on the unmodified fe2a31bd payload model.

The appended proof and 20-field active mask are an explicit private composition,
not an assertion that upstream fe2a31bd already includes 8288. Legacy models,
source files, fixtures and expected roots are never changed.
"""
import argparse
import hashlib
import importlib
import json
import os
from pathlib import Path

PROFILE = "pq8288-87000095-sighash-v1"
REVISION = "fe2a31bd5314a673b4fcb21ae8b6a353ca824f35"
SOURCE = Path(os.environ["FE2_SPEC_ROOT"]).resolve()
GLOAS_NORMATIVE_SHA256 = "025d4bda2736fbf5474cc303cbc831eece7f6d6138c9daabd21edaf809d00767"


def freeze(path, data):
    if path.exists() and path.read_bytes() != data:
        raise ValueError("Refusing to replace a different frozen oracle: " + str(path))
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def generate(preset, out):
    spec = importlib.import_module("eth_consensus_specs.gloas." + preset)
    if not Path(spec.__file__).resolve().is_relative_to(SOURCE):
        raise ValueError("Loaded a different reference specification")
    fields = dict(spec.ExecutionPayload.model_fields)
    if len(fields) != 19:
        raise ValueError("Unexpected baseline payload schema")
    annotations = {name: field.annotation for name, field in fields.items()}
    proof_type = type("DependencyProof8288", (spec.ByteList,), {"LIMIT": 1_048_576})
    annotations["dependency_proof"] = proof_type
    private = type("PrivateExecutionPayload8288", (spec.ProgressiveContainer,), {
        "ACTIVE_FIELDS": spec.active_fields(width=20), "__annotations__": annotations,
    })
    records = {}
    for name, legacy, proof in [
        ("empty", spec.ExecutionPayload(), b""),
        ("proof", spec.ExecutionPayload(block_number=7, slot_number=9, extra_data=spec.ExtraData(data=b"private-8288"), transactions=[spec.Transaction(data=[1, 2])], block_access_list=spec.BlockAccessList(data=[192])), bytes(range(32))),
    ]:
        kwargs = {key: getattr(legacy, key) for key in fields}
        extended = private(**kwargs, dependency_proof=proof_type(data=proof))
        for suffix, value in [("legacy", legacy), ("private", extended)]:
            raw = value.encode_bytes()
            root = "0x" + value.hash_tree_root().hex()
            stem = out / preset / (name + "." + suffix)
            freeze(stem.with_suffix(stem.suffix + ".ssz"), raw)
            freeze(stem.with_suffix(stem.suffix + ".root"), (root + "\n").encode())
            records[name + "." + suffix] = {"length": len(raw), "sha256": hashlib.sha256(raw).hexdigest(), "root": root}
        assert legacy.hash_tree_root() != extended.hash_tree_root()
        assert private.decode_bytes(extended.encode_bytes()).encode_bytes() == extended.encode_bytes()
    try:
        private(**kwargs, dependency_proof=proof_type(data=b"\x00" * 1_048_577))
    except (ValueError, TypeError):
        pass
    else:
        raise AssertionError("Unbounded proof accepted by independent model")
    return records


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Reference assertions must remain enabled")
    if hashlib.sha256((SOURCE / "specs/gloas/beacon-chain.md").read_bytes()).hexdigest() != GLOAS_NORMATIVE_SHA256:
        raise ValueError("The independent baseline normative source differs")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=Path(__file__).parent)
    out = parser.parse_args().output
    manifest = {"profile": PROFILE, "base_revision": REVISION,
                "private_extension": "Append ByteList[1048576] dependency_proof and activate field 19",
                "proof_bytes": "Synthetic SSZ-only bytes; not cryptographic proof acceptance",
                "presets": {preset: generate(preset, out) for preset in ["mainnet", "minimal"]}}
    freeze(out / "manifest.json", (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode())
