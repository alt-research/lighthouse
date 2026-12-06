"""Freeze independent integrated-Heze/PQ oracles from unmodified fe2a31bd.

Use FE2_SPEC_ROOT and its generated pyspec on PYTHONPATH. Output is immutable:
a differing existing byte or root is an error, never a regeneration waiver.
"""
import argparse
import hashlib
import importlib
import json
import os
from pathlib import Path

REVISION = "fe2a31bd5314a673b4fcb21ae8b6a353ca824f35"
SOURCE_BLOBS = {"specs/heze/beacon-chain.md":"da1de521efd7f66517bdd95a4797a50fa5467eeb","specs/heze/fork.md":"8b6299943aef287970a53cbf51b08665a3f83a5c","specs/heze/p2p-interface.md":"8022ff74d6a8381da1dd1f4cc501d6e1d7c3c012","specs/heze/validator.md":"31c3d8e6d644005f2d17ddd2078e5bcc5b0e1824","specs/_features/pq/beacon-chain.md":"44669828a2b8e06c4f4ac27bf2196c990f71aba0","specs/_features/pq/fork.md":"e891751d7e82c6ae674279e37a3660712655b287","specs/_features/pq/p2p-interface.md":"275ab22b6c3274641e26172e1fc1cef6cb717930","specs/_features/pq/validator.md":"484215b667546c273746af14481eec5cec3d9ac2","pysetup/spec_builders/pq.py":"0bfef8905009cb93a3503461a011fff93b490ba4"}
SOURCE = Path(os.environ["FE2_SPEC_ROOT"]).resolve()


def freeze(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists() and path.read_bytes() != data:
        raise ValueError("Refusing to replace a nonidentical frozen oracle: " + str(path))
    path.write_bytes(data)


def save(out, name, value):
    data = value.encode_bytes()
    root = "0x" + value.hash_tree_root().hex()
    freeze(out / (name + ".ssz"), data)
    freeze(out / (name + ".root"), (root + "\n").encode())
    return {"length": len(data), "sha256": hashlib.sha256(data).hexdigest(), "root": root}


def generate(preset, out):
    modules = [importlib.import_module("eth_consensus_specs." + fork + "." + preset)
               for fork in ["gloas", "heze", "pq"]]
    gloas, heze, pq = modules
    for module in modules:
        if not Path(module.__file__).resolve().is_relative_to(SOURCE):
            raise ValueError("Loaded a different executable specification")
    heze.config = heze.config._replace(HEZE_FORK_EPOCH=2)
    pq.config = pq.config._replace(HEZE_FORK_EPOCH=2, PQ_FORK_EPOCH=4)
    from eth_consensus_specs.test.helpers.genesis import create_genesis_state
    cases = {}
    slots = int(gloas.SLOTS_PER_EPOCH)
    for label, registered in [("unregistered", False), ("mixed", True)]:
        # Populate every slot's committee for the unmodified Gloas PTC sampler.
        count = max(16, 2 * slots)
        pre = create_genesis_state(gloas, [32_000_000_000] * count, 32_000_000_000, builder_count=2)
        pre.slot = 2 * slots
        pre.latest_block_header.slot = 2 * slots - 1
        pre.eth1_data.deposit_count = 17
        pre.eth1_deposit_index = 9
        for index, owner in [(0, 31), (1, 32)]:
            pre.validators[index].withdrawal_credentials = bytes([2]) + bytes(11) + bytes([owner]) * 20
        pre.validators[2].slashed = True
        pre.validators[2].withdrawable_epoch = 90
        pre.validators[3].withdrawable_epoch = 1
        previous_requests = gloas.ExecutionRequests(withdrawals=[gloas.WithdrawalRequest(
            source_address=bytes([31]) * 20, validator_pubkey=pre.validators[0].pubkey, amount=2)])
        pre.latest_execution_payload_bid.execution_requests_root = previous_requests.hash_tree_root()
        pre.latest_execution_payload_bid.slot = 2 * slots - 1
        pre.latest_execution_payload_bid.block_hash = bytes([44]) * 32
        quorum = gloas.get_builder_payment_quorum_threshold(pre)
        for index, (builder, weight) in enumerate([(0, quorum), (1, quorum), (1, quorum - 1)]):
            pre.builder_pending_payments[index] = gloas.BuilderPendingPayment(
                weight=weight, withdrawal=gloas.BuilderPendingWithdrawal(
                    builder_index=builder, amount=10, fee_recipient=bytes([7]) * 20))
        pre.builder_pending_withdrawals.append(gloas.BuilderPendingWithdrawal(
            builder_index=1, amount=3, fee_recipient=bytes([8]) * 20))
        for key in [pre.validators[0].pubkey, pre.validators[1].pubkey, bytes([99]) * 48]:
            pre.pending_deposits.append(gloas.PendingDeposit(pubkey=key, amount=1, slot=0))
        record = {"gloas": save(out, label + ".gloas", pre)}
        state = heze.upgrade_to_heze(pre)
        assert state.latest_execution_payload_bid.encode_bytes() == pre.latest_execution_payload_bid.encode_bytes()
        assert state.fork.previous_version == pre.fork.current_version
        assert len(state.validator_pq_registrations) == len(state.builder_pq_registrations) == 0
        record["heze_initial"] = save(out, label + ".heze-initial", state)
        if registered:
            for index, owner, data in [
                (0, 31, bytes([7]) * 32 + bytes([8]) * 32),
                (1, 32, bytes(pq.compute_legacy_xmss_pubkey(state.validators[2].pubkey)) + bytes(32)),
            ]:
                heze.process_validator_pq_registration_request(state, heze.ValidatorPQRegistrationRequest(
                    source_address=bytes([owner]) * 20, validator_pubkey=state.validators[index].pubkey,
                    pq_data=data))
            heze.process_builder_pq_registration_request(state, heze.BuilderPQRegistrationRequest(
                source_address=state.builders[0].execution_address, builder_pubkey=state.builders[0].pubkey,
                pq_data=bytes([42]) * 32))
            assert len(state.validator_pq_registrations) == 2 and len(state.builder_pq_registrations) == 1
        record["heze_registered"] = save(out, label + ".heze-registered", state)
        # A later Heze proposal commits the seven-list predecessor format.
        state = state.copy()
        state.slot = 4 * slots
        state.latest_block_header.slot = 4 * slots - 1
        state.latest_execution_payload_bid.slot = 4 * slots - 1
        state.latest_execution_payload_bid.execution_requests_root = heze.ExecutionRequests().hash_tree_root()
        record["pq_pre"] = save(out, label + ".pq-pre", state)
        post = pq.upgrade_to_pq(state)
        assert post.latest_execution_payload_bid.encode_bytes() == state.latest_execution_payload_bid.encode_bytes()
        assert post.fork.previous_version == state.fork.current_version
        record["pq"] = save(out, label + ".pq", post)
        cases[label] = record
    requests = heze.ExecutionRequests(
        validator_pq_registrations=[heze.ValidatorPQRegistrationRequest(
            source_address=bytes([1]) * 20, validator_pubkey=bytes([2]) * 48, pq_data=bytes([3]) * 64)],
        builder_pq_registrations=[heze.BuilderPQRegistrationRequest(
            source_address=bytes([4]) * 20, builder_pubkey=bytes([5]) * 48, pq_data=bytes([6]) * 32)])
    encoded_requests = heze.get_execution_requests_list(requests)
    assert [bytes(item[:1]) for item in encoded_requests] == [bytes([5]), bytes([6])]
    assert [len(item) for item in encoded_requests] == [133, 101]
    wire = {"heze_requests": save(out, "heze-requests", requests),
            "heze_body": save(out, "heze-body", heze.BeaconBlockBody(
                graffiti=bytes([18]) * 32, parent_execution_requests=requests)),
            "pq_body": save(out, "pq-body", pq.BeaconBlockBody(graffiti=bytes([19]) * 32)),
            "pq_indexed": save(out, "pq-indexed", pq.IndexedAttestation(
                attesting_indices=[1, 3], proof=pq.AttestationProof(data=bytes([13, 14]))))}
    return {"cases": cases, "wire": wire}


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("The unmodified reference specification requires Python assertions")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=Path(__file__).parent)
    args = parser.parse_args()
    for name, expected in SOURCE_BLOBS.items():
        data = (SOURCE / name).read_bytes()
        actual = hashlib.sha1(b"blob " + str(len(data)).encode() + bytes([0]) + data).hexdigest()
        if actual != expected:
            raise ValueError("Normative source differs: " + name)
    report = {"revision": REVISION, "source_blobs": SOURCE_BLOBS,
              "generator": "unmodified official integrated upgrade_to_heze and upgrade_to_pq",
              "presets": {name: generate(name, args.output / name) for name in ["minimal", "mainnet"]}}
    freeze(args.output / "manifest.json", (json.dumps(report, indent=2) + "\n").encode())
    print(json.dumps({"revision": REVISION, "presets": 2, "state_vectors": 20, "wire_vectors": 8}))

