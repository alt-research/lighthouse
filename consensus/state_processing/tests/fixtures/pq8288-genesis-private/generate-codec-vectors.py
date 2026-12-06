"""Independent synthetic codec vectors for the user-selected private genesis.

No signature/proof validity is claimed. Never replaces nonidentical files.
"""
import copy
import json
from pathlib import Path
import rlp
from Crypto.Hash import keccak

def h(data):
    return keccak.new(digest_bits=256, data=data).digest()

def vector(message):
    key = bytes([0x21]) * 32
    claim = key + message
    frames = [[3, 0, bytes.fromhex('00' * 18 + '81a3'), [13300, 0], 0, claim + bytes([0x42]) * 7740],
              [1, 3, b'', [50000, 0], 0, b'']]
    full = [1337, 7, bytes([0xab]) * 20, frames, [10000000, 1], []]
    stripped = copy.deepcopy(full)
    stripped[3][0][5] = [claim, 7740]
    encode = lambda value: bytes([6]) + rlp.encode(value)
    signing = h(encode(stripped))
    resolved = signing if message == bytes(32) else message
    witness_bound = h(bytes([6]) + rlp.encode([signing, h(h(frames[0][5][64:]))]))
    return {"complete": "0x" + encode(full).hex(), "stripped": "0x" + encode(stripped).hex(),
            "signature_hash": "0x" + signing.hex(), "private_transaction_id": "0x" + signing.hex(),
            "merged_proof_id": "0x" + witness_bound.hex(), "key": "0x" + key.hex(),
            "resolved_message": "0x" + resolved.hex(), "deps_hash": "0x" + h(resolved + key).hex()}

if __name__ == '__main__':
    output = Path(__file__).with_name('codec-vectors.json')
    data = (json.dumps({"profile": "pq8288-87000095-sighash-v1", "scope": "synthetic encoding and hashing; not valid crypto", "cases": {"canonical-message": vector(bytes(32)), "explicit-message": vector(bytes([0x31])*32)}}, indent=2) + '\n').encode()
    if output.exists() and output.read_bytes() != data:
        raise RuntimeError('Refusing to replace immutable private-genesis vectors')
    output.write_bytes(data)
