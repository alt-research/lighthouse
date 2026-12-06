"""Independent synthetic header commitments. No proof validity is claimed."""
import hashlib
import json
from pathlib import Path
import rlp
from Crypto.Hash import keccak

def h(data):
    return keccak.new(digest_bits=256, data=data).digest()

empty_trie = h(rlp.encode(b''))
header = [bytes(32), h(rlp.encode([])), bytes(20), bytes([0x11])*32,
          empty_trie, empty_trie, bytes(256), 0, 0, 30000000, 0, 1800000000,
          b'', bytes(32), bytes(8), 1000000000, empty_trie, 0, 0, bytes(32),
          hashlib.sha256(b'').digest(), bytes([0x22])*32, 0]
proof = b'synthetic-codec-only'
full = header + [h(proof), h(bytes([0x31])*32+bytes([0x21])*32)]
result = {"profile": "pq8288-87000095-sighash-v1", "scope": "synthetic independent RLP/Keccak; not valid crypto",
          "proof": "0x"+proof.hex(), "dependency_proof_hash": "0x"+h(proof).hex(),
          "block_deps_hash": "0x"+full[-1].hex(), "header_rlp": "0x"+rlp.encode(full).hex(),
          "header_hash": "0x"+h(rlp.encode(full)).hex(),
          "old_header_rlp": "0x"+rlp.encode(header).hex(), "old_header_hash": "0x"+h(rlp.encode(header)).hex()}
data = (json.dumps(result, indent=2)+'\n').encode()
output=Path(__file__).with_name('header-vectors.json')
if output.exists() and output.read_bytes()!=data:
    raise RuntimeError('Refusing to replace immutable private-genesis vectors')
output.write_bytes(data)
