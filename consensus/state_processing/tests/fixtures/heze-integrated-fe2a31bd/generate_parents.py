"""Freeze latest Heze first-FULL-parent decisions using unmodified fe2a31bd."""
import argparse
import hashlib
import importlib
import json
from pathlib import Path
from generate import REVISION, SOURCE, SOURCE_BLOBS, freeze, save


def generate(preset, out):
    heze = importlib.import_module("eth_consensus_specs.heze." + preset)
    gloas = importlib.import_module("eth_consensus_specs.gloas." + preset)
    for module in [heze, gloas]:
        if not Path(module.__file__).resolve().is_relative_to(SOURCE):
            raise ValueError("Loaded a different executable specification")
    heze.config = heze.config._replace(HEZE_FORK_EPOCH=2)
    initial = Path(__file__).parent / preset / "unregistered.heze-initial.ssz"
    manifest = json.loads((Path(__file__).parent / "manifest.json").read_text())
    data = initial.read_bytes()
    expected = manifest["presets"][preset]["cases"]["unregistered"]["heze_initial"]["sha256"]
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError("The frozen predecessor differs")
    base = heze.BeaconState.decode_bytes(data)
    withdrawal = heze.WithdrawalRequest(source_address=bytes([31]) * 20,
                                      validator_pubkey=base.validators[0].pubkey, amount=2)
    requests = heze.ExecutionRequests(withdrawals=[withdrawal])
    before = gloas.ExecutionRequests(withdrawals=[withdrawal]).hash_tree_root()
    after = requests.hash_tree_root()
    assert before != after
    slots = int(heze.SLOTS_PER_EPOCH)
    records = {}
    for name, parent_slot, empty, addition, commitment, accepted in [
        ("first-full-skipped-slots", 2 * slots - 1, False, None, before, True),
        ("first-full-wrong-heze-root", 2 * slots - 1, False, None, after, False),
        ("first-full-validator-injection", 2 * slots - 1, False, "validator", before, False),
        ("first-full-builder-injection", 2 * slots - 1, False, "builder", before, False),
        ("post-fork-full", 2 * slots, False, None, after, True),
        ("post-fork-wrong-gloas-root", 2 * slots, False, None, before, False),
        ("empty-parent-nonempty-requests", 2 * slots - 1, True, None, before, False),
        ("empty-parent-empty-requests", 2 * slots - 1, True, "empty", before, True),
    ]:
        state = base.copy()
        state.slot = 6 * slots
        state.latest_block_header.slot = 6 * slots - 1
        state.latest_execution_payload_bid.slot = parent_slot
        state.latest_execution_payload_bid.block_hash = bytes([77]) * 32
        state.latest_execution_payload_bid.execution_requests_root = commitment
        incoming = requests.copy()
        if addition == "validator":
            incoming.validator_pq_registrations.append(heze.ValidatorPQRegistrationRequest())
        if addition == "builder":
            incoming.builder_pq_registrations.append(heze.BuilderPQRegistrationRequest())
        if addition == "empty":
            incoming = heze.ExecutionRequests()
        block = heze.BeaconBlock(slot=6 * slots)
        block.body.parent_execution_requests = incoming
        block.body.signed_execution_payload_bid.message.parent_block_hash = bytes([78 if empty else 77]) * 32
        record = {"accepted": accepted,
                  "child_parent_hash": "0x" + bytes(block.body.signed_execution_payload_bid.message.parent_block_hash).hex(),
                  "requests": save(out, name + ".requests", incoming),
                  "bid": save(out, name + ".bid", state.latest_execution_payload_bid)}
        try:
            heze.process_parent_execution_payload(state, block)
            actual = True
        except AssertionError:
            actual = False
        assert actual == accepted, (preset, name, actual, accepted)
        records[name] = record
    return {"input_sha256": expected, "cases": records}


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("The unmodified reference specification requires Python assertions")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=Path(__file__).parent / "parents")
    args = parser.parse_args()
    for name, expected in SOURCE_BLOBS.items():
        data = (SOURCE / name).read_bytes()
        actual = hashlib.sha1(b"blob " + str(len(data)).encode() + bytes([0]) + data).hexdigest()
        if actual != expected:
            raise ValueError("Normative source differs: " + name)
    report = {"revision": REVISION, "heze_fork_epoch": 2,
              "presets": {preset: generate(preset, args.output / preset) for preset in ["minimal", "mainnet"]}}
    freeze(args.output / "manifest.json", (json.dumps(report, indent=2) + "\n").encode())
    print(json.dumps({"revision": REVISION, "cases": 16}))
