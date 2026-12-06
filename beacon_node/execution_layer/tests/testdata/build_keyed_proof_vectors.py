#!/usr/bin/env python3
"""Independent RLP/trie oracle. Requires rlp==5.0.0 and trie==4.0.0.

Pass the immutable EIPs assets/eip-8250/transaction-hash-vectors.json using
--upstream. Every original typed payload is copied without modification.
These upstream vectors exercise hashing, not proof validity or EL activation.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path

import rlp
from trie import HexaryTrie

REVISION = "75fa26cc90d42dbb34e34fa69e7363ae7cc4c7e0"
UPSTREAM_BLOB = "7d374b43a2613b84ce0d33ef1d795ced63796510"
LEGACY = "06f86e0180941111111111111111111111111111111111111111cbca010380c4822710808080c0c5830f424001f842a00102020202020202020202020202020202020202020202020202020202020202a00103030303030303030303030303030303030303030303030303030303030303"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def typed(fields):
    return b"\x06" + rlp.encode(fields)


def vector(name, raw):
    fields = rlp.decode(raw[1:])
    trie = HexaryTrie(db={})
    trie[rlp.encode(0)] = raw
    return {"name": name, "raw_transaction": "0x" + raw.hex(),
            "blob_versioned_hashes": ["0x" + h.hex() for h in fields[-1]],
            "transaction_trie_root": "0x" + trie.root_hash.hex()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--upstream", type=Path, required=True)
    args = parser.parse_args()
    raw = args.upstream.read_bytes()
    git_blob = hashlib.sha1(b"blob " + str(len(raw)).encode() + b"\x00" + raw).hexdigest()
    require(git_blob == UPSTREAM_BLOB, "upstream bytes differ from pinned EIP-8250 asset")
    upstream = json.loads(raw)
    require(len(upstream) == 7, "all seven original cases required")
    cases = [vector(row["name"], bytes.fromhex(row["rawTransaction"][2:])) for row in upstream]
    mixed = rlp.decode(bytes.fromhex(next(row["rawTransaction"][2:] for row in upstream if row["name"] == "mixed"))[1:])
    maximum = copy.deepcopy(mixed)
    maximum[1] = [b"" if i == 0 else bytes([i]) for i in range(16)]
    legacy = rlp.decode(bytes.fromhex(LEGACY)[1:])
    historical = [legacy[0], [b""], b"", *legacy[2:]]
    additional = [vector("maximum-sixteen-keys", typed(maximum)),
                  vector("historical-keyed-signature-list", typed(historical))]
    malformed = []
    for name, keys in [
        ("seventeen-keys", [b"" if i == 0 else bytes([i]) for i in range(17)]),
        ("duplicate-keys", [b"\x01", b"\x01"]),
        ("unsorted-keys", [b"\x02", b"\x01"]),
        ("oversized-key", [b"\x01" * 33]),
        ("nested-key", [[b"\x01"]]),
        ("noncanonical-zero-key", [b"\x00"]),
        ("non-list-keys", b"\x01"),
    ]:
        fields = copy.deepcopy(mixed)
        fields[1] = keys
        malformed.append({"name": name, "raw_transaction": "0x" + typed(fields).hex()})
    for name, seq in [("oversized-sequence", b"\x01" * 9),
                      ("noncanonical-zero-sequence", b"\x00")]:
        fields = copy.deepcopy(mixed)
        fields[2] = seq
        malformed.append({"name": name, "raw_transaction": "0x" + typed(fields).hex()})
    fields = copy.deepcopy(mixed)
    fields[1], fields[2] = [], b"\xff" * 8
    malformed.append({"name": "empty-keys-max-sequence", "raw_transaction": "0x" + typed(fields).hex()})
    fields = copy.deepcopy(mixed)
    fields[-1][0] = b"\x00" + fields[-1][0][1:]
    malformed.append({"name": "wrong-blob-version", "raw_transaction": "0x" + typed(fields).hex()})
    valid = typed(mixed)
    for name, invalid in [("trailing-bytes", valid + b"\x00"),
                          ("truncated-payload", valid[:-1]),
                          ("extra-field", typed([*mixed, []]))]:
        malformed.append({"name": name, "raw_transaction": "0x" + invalid.hex()})
    here = Path(__file__).resolve().parent
    (here / "keyed-hash-vectors-75fa26cc.json").write_bytes(raw)
    report = {"revision": REVISION, "source_blob": git_blob,
              "upstream_sha256": hashlib.sha256(raw).hexdigest(),
              "source": "https://github.com/ethereum/EIPs/blob/7188434ff8a816c192663fb8b150ae344ad52fa3/assets/eip-8250/transaction-hash-vectors.json",
              "cases": cases, "additional_cases": additional, "malformed": malformed}
    (here / "keyed-proof-75fa26cc.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps({"upstream_cases": len(cases), "additional": len(additional),
                      "malformed": len(malformed), "upstream_sha256": report["upstream_sha256"]}))


if __name__ == "__main__":
    main()
