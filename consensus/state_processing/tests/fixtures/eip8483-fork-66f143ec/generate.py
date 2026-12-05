"""New independent selected-profile EIP-8483 upgrade vector; never rewrites prior captures."""
import hashlib
import json
from pathlib import Path
from eth_consensus_specs.eip8483 import minimal as post_spec
from eth_consensus_specs.gloas import minimal as pre_spec
from eth_consensus_specs.test.helpers.genesis import create_genesis_state

REVISION = "66f143ec87da07452e3059b0954584014043125e"
OUT = Path(__file__).parent

if __name__ == "__main__":
    pre = create_genesis_state(pre_spec, [32_000_000_000] * 16, 32_000_000_000, builder_count=2)
    pre.slot = 16
    pre.latest_block_header.slot = 15
    pre.latest_execution_payload_bid.slot = 15
    pre.latest_execution_payload_bid.block_hash = bytes([0x42]) * 32
    pre.latest_execution_payload_bid.execution_requests_root = pre_spec.hash_tree_root(pre_spec.ExecutionRequests())
    pre.latest_block_hash = bytes([0x41]) * 32
    post = post_spec.upgrade_to_eip8483(pre)
    rows = {}
    for name, value in [("pre.ssz", pre), ("post.ssz", post)]:
        data = value.encode_bytes()
        (OUT / name).write_bytes(data)
        rows[name] = {"sha256": hashlib.sha256(data).hexdigest(), "root": value.hash_tree_root().hex()}
    (OUT / "manifest.json").write_text(json.dumps({"revision": REVISION, "generator": "official eip8483.upgrade_to_eip8483", "files": rows}, indent=2) + "\n")
