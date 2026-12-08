#!/usr/bin/env python3
"""Freeze full native SSZ layouts using unmodified PQ780d3d1f pyspec.

These are encoding-only inputs, deliberately not valid blocks or signatures.
Set PQ022_SPEC_ROOT to the complete pinned source with its generated modules.
Existing fixture bytes and roots are immutable; --check never writes files.
"""
import argparse
import gzip
import hashlib
import importlib
import io
import json
import os
from pathlib import Path

REVISION = "780d3d1f6f2d70e54adf277ae124a53b95011bc2"
HERE = Path(__file__).resolve().parent
SOURCE_FILES = json.loads((HERE / "sources.json").read_text())["files"]
NAMES = ["Attestation", "IndexedAttestation", "AttesterSlashing", "AggregateAndProof",
         "SignedAggregateAndProof", "ExecutionRequests", "SignedExecutionPayloadBid",
         "ExecutionPayloadEnvelope", "SignedExecutionPayloadEnvelope", "BeaconBlockBody",
         "BeaconBlock", "SignedBeaconBlock", "BeaconState"]


def freeze(path, data, check):
    if path.exists():
        if path.read_bytes() != data:
            raise ValueError("Refusing to replace frozen oracle: " + str(path))
    elif check:
        raise ValueError("Missing frozen oracle: " + str(path))
    else:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)


def patterned(value, seed):
    """Fill each field independently, retaining exact declared SSZ shapes."""
    from ssz.bitfields import BitList, BitVector, ProgressiveBitList
    from ssz.boolean import Boolean
    from ssz.byte_arrays import ByteList, ByteVector
    from ssz.collections import List, ProgressiveList, Vector
    from ssz.container import Container, ProgressiveContainer
    from ssz.uint import BaseUint
    cls = type(value)
    seed %= 251
    if isinstance(value, Boolean):
        return cls(seed % 2)
    if isinstance(value, BaseUint):
        return cls(seed)
    if isinstance(value, ByteVector):
        return cls(bytes((seed + i) % 251 for i in range(cls.LENGTH)))
    if isinstance(value, ByteList):
        return cls(data=bytes([seed]))
    if isinstance(value, BitVector):
        return cls(data=[bool((seed + i) % 2) for i in range(cls.LENGTH)])
    if isinstance(value, (BitList, ProgressiveBitList)):
        return cls(data=[True, False, True])
    if isinstance(value, (Container, ProgressiveContainer)):
        result = value.model_copy(deep=True)
        for i, name in enumerate(cls.model_fields):
            setattr(result, name, patterned(getattr(result, name), seed + i + 1))
        return result
    if isinstance(value, (List, ProgressiveList)):
        return cls(data=[patterned(cls.ELEMENT_TYPE(), seed + 1)])
    if isinstance(value, Vector):
        result = value.model_copy(deep=True)
        # Exercise large vectors sparsely; the unmodified codec still encodes
        # and merkleizes their complete declared lengths.
        limit = cls.LENGTH if cls.LENGTH <= 32 else 2
        for i in range(limit):
            result.data[i] = patterned(cls.ELEMENT_TYPE(), seed + i + 1)
        return result
    raise TypeError("Unqualified SSZ input type: " + str(cls))


def generate(source, output, check):
    for item in SOURCE_FILES:
        actual = hashlib.sha256((source / item["path"]).read_bytes()).hexdigest()
        if actual != item["sha256"]:
            raise ValueError("Pinned source changed: " + item["path"])
    report = {"revision": REVISION, "scope": "encoding-only; no transition or cryptographic validity claim",
              "source_files": SOURCE_FILES, "presets": {}}
    fixed = json.loads((HERE / "fixed-schema.json").read_text())["fixtures"]
    for preset in ["minimal", "mainnet"]:
        module = importlib.import_module("eth_consensus_specs.pq." + preset)
        if not Path(module.__file__).resolve().is_relative_to(source):
            raise ValueError("Imported a different reference source")
        assert int(module.XMSS_SIGNATURE_SIZE) == 1556
        assert int(module.PTC_SIZE_PQ) == (8 if preset == "minimal" else 32)
        # The hand-written stdlib oracle must independently agree with the
        # unmodified generated specification on all fixed container roots.
        fixed_types = {name: getattr(module, name) for name in ["SignedBeaconBlockHeader", "SingleAttestation",
                       "PayloadAttestationMessage", "SignedProposerPreferences", "ProposerSlashing"]}
        fixed_types["PTC_" + preset] = module.PayloadTimelinessCommittee
        fixed_types["PTC_window_" + preset] = module.PayloadTimelinessCommitteeWindow
        for name, cls in fixed_types.items():
            for fixture in fixed[name]:
                raw = bytes.fromhex(fixture["ssz"])
                value = cls.decode_bytes(raw)
                assert value.encode_bytes() == raw
                assert "0x" + value.hash_tree_root().hex() == fixture["root"], name
        cases = {}
        for name in NAMES:
            cls = getattr(module, name)
            for label, value in [("zero", cls()), ("pattern", patterned(cls(), 7))]:
                raw = value.encode_bytes()
                # Decode again in the independent implementation as a guard
                # against a fixture constructor violating its own shape.
                assert cls.decode_bytes(raw).encode_bytes() == raw
                stream = io.BytesIO()
                with gzip.GzipFile(fileobj=stream, filename="", mode="wb", mtime=0) as compressed:
                    compressed.write(raw)
                data = stream.getvalue()
                relative = f"{preset}/{name}.{label}.ssz.gz"
                freeze(output / relative, data, check)
                cases[name + "." + label] = {"file": relative, "length": len(raw),
                    "sha256": hashlib.sha256(raw).hexdigest(), "gzip_sha256": hashlib.sha256(data).hexdigest(),
                    "root": "0x" + value.hash_tree_root().hex()}
        report["presets"][preset] = cases
    freeze(output / "native-schema.json", (json.dumps(report, indent=2) + "\n").encode(), check)
    print(json.dumps({"revision": REVISION, "presets": 2, "native_vectors": 52, "check": check}))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if not __debug__:
        raise RuntimeError("Reference assertions must stay enabled")
    generate(Path(os.environ["PQ022_SPEC_ROOT"]).resolve(), HERE, args.check)


if __name__ == "__main__":
    main()
