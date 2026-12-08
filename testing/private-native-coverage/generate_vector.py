#!/usr/bin/env python3
"""Independent ordinary-SSZ oracle for our private v1 coverage sidecar.

This is not an upstream consensus container or domain assignment. No client
implementation is imported; field packing, Merkleization and signing data use
Python's standard library. Existing source-pinned consensus oracles are separate.
"""
import argparse
import hashlib
import json
import struct
from pathlib import Path


def digest(value):
    return hashlib.sha256(value).digest()


def merkleize(chunks):
    width = 1 << (len(chunks) - 1).bit_length()
    layer = chunks + [bytes(32)] * (width - len(chunks))
    while len(layer) > 1:
        layer = [digest(layer[i] + layer[i + 1]) for i in range(0, len(layer), 2)]
    return layer[0]


def generate():
    u64 = lambda value: struct.pack('<Q', value)
    word = lambda value: u64(value) + bytes(24)
    encode = lambda value: '0x' + value.hex()
    roots = [bytes([9]) * 32, bytes([10]) * 32] + [bytes(32)] * 14
    bits = b'\x03\x00'
    fields = [word(2), word(4), word(5), bytes([1]) * 32,
              bytes([2]) * 32, word(1), bytes([3]) * 32,
              bits + bytes(30), merkleize(roots)]
    message_root = merkleize(fields)
    fork_version = bytes.fromhex('82880004')
    genesis = bytes([7]) * 32
    fork_root = digest(fork_version + bytes(28) + genesis)
    domain = bytes.fromhex('82880c01') + fork_root[:28]
    wire = (u64(2) + u64(4) + u64(5) + bytes([1]) * 32 + bytes([2]) * 32
            + u64(1) + bytes([3]) * 32 + bits + b''.join(roots))
    assert len(wire) == 642
    return {
        'status': 'private independent-genesis selection sidecar; not an upstream assignment',
        'fork_version': encode(fork_version),
        'genesis_validators_root': encode(genesis),
        'message': {
            'slot': '2', 'proposer_index': '4', 'builder_index': '5',
            'parent_block_root': encode(bytes([1]) * 32), 'bid_root': encode(bytes([2]) * 32),
            'inclusion_list_slot': '1', 'dependent_root': encode(bytes([3]) * 32),
            'committee_bits': encode(bits), 'inclusion_list_roots': [encode(root) for root in roots],
        },
        'message_ssz': encode(wire), 'message_root': encode(message_root),
        'domain': encode(domain), 'signing_root': encode(digest(message_root + domain)),
    }


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    path = Path(__file__).with_name('vector.json')
    data = json.dumps(generate(), indent=2) + '\n'
    if args.check:
        assert path.read_text() == data, 'private coverage vector differs from independent oracle'
        print('Private native coverage v1 wire/domain/signing oracle: unchanged')
    else:
        path.write_text(data)
