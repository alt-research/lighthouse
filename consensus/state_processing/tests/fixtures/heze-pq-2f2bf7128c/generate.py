"""Generate independent Heze/EIP-8483/PQ bytes with unmodified consensus-specs.

Use the generated minimal pyspec at the immutable REVISION on PYTHONPATH.
Never replace historical profile vectors with these distinct-schema fixtures.
"""
import hashlib
import json
from pathlib import Path

from eth_consensus_specs.gloas import minimal as gloas
from eth_consensus_specs.heze import minimal as heze
from eth_consensus_specs.eip8483 import minimal as eip8483
from eth_consensus_specs.pq import minimal as pq
from eth_consensus_specs.test.helpers.genesis import create_genesis_state

REVISION = "2f2bf7128c2431f947d4c605fbeda819b9301212"
OUT = Path(__file__).parent


def save(name, value):
    data = value.encode_bytes()
    path = OUT / name
    if path.exists() and path.read_bytes() != data:
        raise ValueError(f"Refusing to replace a nonidentical frozen oracle: {name}")
    path.write_bytes(data)
    root_file = OUT / name.replace(".ssz", ".root")
    root_data = "0x" + value.hash_tree_root().hex() + "\n"
    if root_file.exists() and root_file.read_text() != root_data:
        raise ValueError(f"Refusing to replace a nonidentical frozen root: {name}")
    root_file.write_text(root_data)
    return {"length": len(data), "sha256": hashlib.sha256(data).hexdigest(),
            "root": "0x" + value.hash_tree_root().hex()}


def generate(registered):
    pre = create_genesis_state(gloas, [32_000_000_000] * 16, 32_000_000_000, builder_count=2)
    pre.slot = 16
    pre.latest_block_header.slot = 15
    pre.eth1_data.deposit_count = 17
    pre.eth1_deposit_index = 9
    pre.validators[0].withdrawal_credentials = bytes([2]) + bytes(11) + bytes([31]) * 20
    pre.validators[1].withdrawal_credentials = bytes([2]) + bytes(11) + bytes([32]) * 20
    pre.validators[2].slashed = True
    pre.validators[2].withdrawable_epoch = 90
    pre.validators[3].withdrawable_epoch = 1
    parent_requests = gloas.ExecutionRequests(withdrawals=[gloas.WithdrawalRequest(
        source_address=bytes([31]) * 20, validator_pubkey=pre.validators[0].pubkey, amount=2,
    )])
    pre.latest_execution_payload_bid.execution_requests_root = parent_requests.hash_tree_root()
    pre.latest_execution_payload_bid.slot = 15
    pre.latest_execution_payload_bid.block_hash = bytes([44]) * 32
    quorum = gloas.get_builder_payment_quorum_threshold(pre)
    for index, (builder, weight) in enumerate([(0, quorum), (1, quorum), (1, quorum - 1)]):
        pre.builder_pending_payments[index] = gloas.BuilderPendingPayment(
            weight=weight, withdrawal=gloas.BuilderPendingWithdrawal(
                builder_index=builder, amount=10, fee_recipient=bytes([7]) * 20,
            ),
        )
    pre.builder_pending_withdrawals.append(gloas.BuilderPendingWithdrawal(
        builder_index=1, amount=3, fee_recipient=bytes([8]) * 20,
    ))
    for key in [pre.validators[0].pubkey, pre.validators[1].pubkey, bytes([99]) * 48]:
        pre.pending_deposits.append(gloas.PendingDeposit(pubkey=key, amount=1, slot=0))
    middle = heze.upgrade_to_heze(pre)
    predecessor = eip8483.upgrade_to_eip8483(middle)
    if registered:
        eip8483.process_validator_pq_registration_request(predecessor, eip8483.ValidatorPQRegistrationRequest(
            source_address=bytes([31]) * 20, validator_pubkey=predecessor.validators[0].pubkey,
            pq_data=bytes([7]) * 32 + bytes([8]) * 32,
        ))
        eip8483.process_validator_pq_registration_request(predecessor, eip8483.ValidatorPQRegistrationRequest(
            source_address=bytes([32]) * 20, validator_pubkey=predecessor.validators[1].pubkey,
            pq_data=bytes(pq.compute_legacy_xmss_pubkey(predecessor.validators[2].pubkey)) + bytes(32),
        ))
        eip8483.process_builder_pq_registration_request(predecessor, eip8483.BuilderPQRegistrationRequest(
            source_address=predecessor.builders[0].execution_address,
            builder_pubkey=predecessor.builders[0].pubkey, pq_data=bytes([42]) * 32,
        ))
        assert len(predecessor.validator_pq_registrations) == 2
        assert len(predecessor.builder_pq_registrations) == 1
    post = pq.upgrade_to_pq(predecessor)
    assert post.latest_execution_payload_bid == predecessor.latest_execution_payload_bid
    assert post.proposer_lookahead == predecessor.proposer_lookahead
    assert post.ptc_window == predecessor.ptc_window
    label = "mixed" if registered else "unregistered"
    return {suffix: save(f"{label}.{suffix}.ssz", value) for suffix, value in [
        ("gloas", pre), ("heze", middle), ("eip8483", predecessor), ("pq", post),
    ]}


def wire_cases():
    requests = pq.ExecutionRequests(
        validator_pq_registrations=[pq.ValidatorPQRegistrationRequest(
            source_address=bytes([1]) * 20, validator_pubkey=bytes([2]) * 48,
            pq_data=bytes([3]) * 64,
        )],
        builder_pq_registrations=[pq.BuilderPQRegistrationRequest(
            source_address=bytes([4]) * 20, builder_pubkey=bytes([5]) * 48,
            pq_data=bytes([6]) * 32,
        )],
        validator_preregistrations=[pq.ValidatorPreregistrationRequest(
            pubkey=bytes([7]) * 32, withdrawal_credentials=bytes([8]) * 32, vrf_root=bytes([9]) * 32,
        )],
        builder_preregistrations=[pq.BuilderPreregistrationRequest(
            pubkey=bytes([10]) * 32, withdrawal_credentials=bytes([11]) * 32,
        )],
        voluntary_exits=[pq.VoluntaryExitRequest(pubkey=bytes([12]) * 32)],
    )
    indexed = pq.IndexedAttestation(attesting_indices=[1, 3], proof=pq.AttestationProof(data=bytes([13, 14])))
    slashing = pq.AttesterSlashing(attestation_1=indexed, attestation_2=indexed.copy())
    body = pq.BeaconBlockBody(graffiti=bytes([15]) * 32, parent_execution_requests=requests,
                              attester_slashings=[slashing], proof=pq.AttestationProof(data=bytes([16, 17])))
    return {name: save(f"{name}.ssz", value) for name, value in [
        ("pq-requests", requests), ("pq-indexed-attestation", indexed),
        ("pq-attester-slashing", slashing), ("pq-body", body),
        ("heze-body", heze.BeaconBlockBody(graffiti=bytes([18]) * 32)),
        ("eip8483-body", eip8483.BeaconBlockBody(graffiti=bytes([19]) * 32)),
    ]}


if __name__ == "__main__":
    report = {"revision": REVISION, "preset": "minimal",
              "generator": "unmodified official upgrade_to_heze/upgrade_to_eip8483/upgrade_to_pq",
              "cases": {"mixed": generate(True), "unregistered": generate(False)},
              "wire": wire_cases()}
    manifest = OUT / "manifest.json"
    data = json.dumps(report, indent=2) + "\n"
    if manifest.exists() and manifest.read_text() != data:
        raise ValueError("Refusing to replace a nonidentical frozen manifest")
    manifest.write_text(data)
    print(json.dumps({"revision": REVISION, "state_vectors": 8, "wire_vectors": 6}))
