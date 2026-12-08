#!/usr/bin/env python3
"""Independent fixed-container SSZ oracle for PQ780d3d1f.

No Lighthouse code, Rust output or cryptographic implementation is imported.
The patterned signatures are encoding inputs, not valid XMSS signatures.
Run with --check to compare the committed fixture without rewriting it.
"""
import argparse
import hashlib
import json
from pathlib import Path

REVISION = "780d3d1f6f2d70e54adf277ae124a53b95011bc2"
OUTPUT = Path(__file__).with_name("fixed-schema.json")
ZERO = bytes(32)


def u64(value):
    return value.to_bytes(8, "little")


def merkleize(chunks):
    chunks = list(chunks)
    width = 1 << (max(1, len(chunks)) - 1).bit_length()
    chunks += [ZERO] * (width - len(chunks))
    while len(chunks) > 1:
        chunks = [hashlib.sha256(chunks[i] + chunks[i + 1]).digest()
                  for i in range(0, len(chunks), 2)]
    return chunks[0]


def byte_vector_root(data):
    return merkleize(data[i:i + 32].ljust(32, b"\0") for i in range(0, len(data), 32))


def container(fields):
    return b"".join(field[0] for field in fields), merkleize(field[1] for field in fields)


def uint(value):
    data = u64(value)
    return data, data.ljust(32, b"\0")


def fixed(data):
    return data, byte_vector_root(data)


def generate():
    fixtures = {}
    for patterned in [False, True]:
        salt = int(patterned)
        root = lambda n: bytes([salt * n]) * 32
        signature = bytes((i * 17 + 3) % 256 for i in range(1556)) if patterned else bytes(1556)
        sig = fixed(signature)
        header = container([uint(19 * salt), uint(7 * salt), fixed(root(1)), fixed(root(2)), fixed(root(3))])
        checkpoint = container([uint(2 * salt), fixed(root(4))])
        target = container([uint(3 * salt), fixed(root(5))])
        attestation_data = container([uint(25 * salt), uint(salt), fixed(root(6)), checkpoint, target])
        payload_data = container([fixed(root(7)), uint(23 * salt), fixed(bytes([salt])), fixed(bytes([0]))])
        preferences = container([fixed(root(8)), uint(31 * salt), uint(11 * salt), fixed(bytes([salt * 9]) * 20), uint(30_000_000 * salt)])
        signed_header = container([header, sig])
        values = {
            "SignedBeaconBlockHeader": signed_header,
            "SingleAttestation": container([uint(salt), uint(9 * salt), attestation_data, sig]),
            "PayloadAttestationMessage": container([uint(13 * salt), payload_data, sig]),
            "SignedProposerPreferences": container([preferences, sig]),
            "ProposerSlashing": container([signed_header, signed_header]),
        }
        for name, (encoded, digest) in values.items():
            fixtures.setdefault(name, []).append({"ssz": encoded.hex(), "root": "0x" + digest.hex()})
    for name, size, window in [("mainnet", 32, 96), ("minimal", 8, 24)]:
        committees = [b"".join(u64((i * size + j) % 4093) for j in range(size)) for i in range(window)]
        fixtures["PTC_" + name] = [{"ssz": committees[0].hex(), "root": "0x" + byte_vector_root(committees[0]).hex()}]
        fixtures["PTC_window_" + name] = [{"ssz": b"".join(committees).hex(), "root": "0x" + merkleize(byte_vector_root(c) for c in committees).hex()}]
    return {"revision": REVISION, "oracle": "independent Python stdlib SSZ; signatures are encoding-only inputs", "fixtures": fixtures}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    encoded = json.dumps(generate(), indent=2) + "\n"
    if args.check:
        assert OUTPUT.read_text() == encoded, "fixed schema fixture differs"
        print("PQ780d3d1f fixed schema oracle: unchanged")
    else:
        OUTPUT.write_text(encoded)


if __name__ == "__main__":
    main()
