"""Run with PYTHONPATH pointing to unmodified consensus-specs 66f143ec pyspec."""
from pathlib import Path
import hashlib
import json
from eth_consensus_specs.eip8483 import minimal as spec

OUT = Path(__file__).resolve().parent
SOURCE = OUT.parents[3] / "state_processing/tests/fixtures/eip8483-fork-66f143ec/post.ssz"
raw = SOURCE.read_bytes()
assert hashlib.sha256(raw).hexdigest() == "38255f13864bb58833c9879c9a2f84ed040cce77c1fc85c7cf1dc29c8d3f0a40"
state = spec.BeaconState.decode_bytes(raw)
assert state.hash_tree_root().hex() == "2355b2e37b9ec2642917056ba461b893d9639be73b54cb4d5d6a47a52f58f07f"
manifest = {"revision": "66f143ec87da07452e3059b0954584014043125e", "input_sha256": hashlib.sha256(raw).hexdigest(), "state_root": state.hash_tree_root().hex(), "proofs": {}}
def freeze(name, data):
    target = OUT / name
    if target.exists() and target.read_bytes() != data:
        raise RuntimeError("Refusing to replace nonidentical fixture: " + name)
    target.write_bytes(data)
for name, path in [("current", ("current_sync_committee",)), ("next", ("next_sync_committee",)), ("finalized", ("finalized_checkpoint", "root"))]:
    index = spec.get_generalized_index(spec.BeaconState, *path)
    proof = spec.compute_merkle_proof(state, index)
    data = b"".join(bytes(node) for node in proof)
    freeze(name + ".ssz", data)
    manifest["proofs"][name] = {"gindex": index, "sha256": hashlib.sha256(data).hexdigest(), "length": len(proof)}
freeze("manifest.json", (json.dumps(manifest, indent=2) + "\n").encode())
