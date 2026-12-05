"""Generate new migration vectors from consensus-specs 0e087acf.

Generate that checkout's pyspec first, then put its tests/core/pyspec on
PYTHONPATH. These fixtures are independent of the selected-profile PQ vectors.
"""
import hashlib
import json
from pathlib import Path

from eth_consensus_specs.eip8483 import minimal as pre_spec
from eth_consensus_specs.gloas import minimal as gloas
from eth_consensus_specs.pq import minimal as pq
from eth_consensus_specs.test.helpers.genesis import create_genesis_state

REVISION = "0e087acfaeba568e4c5dae16ac6044ce86316b14"
OUT = Path(__file__).parent


def write(name, value):
    data = value.encode_bytes()
    (OUT / name).write_bytes(data)
    return {"sha256": hashlib.sha256(data).hexdigest(), "root": value.hash_tree_root().hex()}


def generate(registered):
    state = create_genesis_state(pre_spec, [32_000_000_000] * 16, 32_000_000_000, builder_count=2)
    state.slot = 16
    state.validators[2].slashed = True
    state.validators[2].withdrawable_epoch = 90
    state.validators[3].withdrawable_epoch = 1
    if registered:
        state.validator_pq_registrations.append(pre_spec.ValidatorPQRegistration(validator_index=0, pq_data=bytes([7]) * 32 + bytes([8]) * 32))
        # A registration cannot steal any legacy validator's deterministic key.
        state.validator_pq_registrations.append(pre_spec.ValidatorPQRegistration(validator_index=1, pq_data=bytes(pq.compute_legacy_xmss_pubkey(state.validators[2].pubkey)) + bytes(32)))
        state.builder_pq_registrations.append(pre_spec.BuilderPQRegistration(builder_pubkey=state.builders[0].pubkey, pq_data=bytes([42]) * 32))
    for key in [state.validators[0].pubkey, state.validators[1].pubkey, pre_spec.BLSPubkey(bytes([99]) * 48)]:
        state.pending_deposits.append(pre_spec.PendingDeposit(pubkey=key, amount=1, slot=0))
    quorum = pre_spec.get_builder_payment_quorum_threshold(state)
    for i, (builder, weight) in enumerate([(0, quorum), (1, quorum), (1, quorum - 1)]):
        state.builder_pending_payments[i] = pre_spec.BuilderPendingPayment(weight=weight, withdrawal=pre_spec.BuilderPendingWithdrawal(builder_index=builder, amount=10, fee_recipient=bytes([7]) * 20))
    post = pq.upgrade_to_pq(state)
    # The migration helper's legacy input deliberately omits the two EIP-8483
    # fields; retain the complete predecessor as well for future node integration.
    legacy = gloas.BeaconState(**{name: getattr(state, name) for name in gloas.BeaconState.model_fields})
    name = "mixed" if registered else "unregistered"
    rows = {}
    for suffix, value in [("legacy.ssz", legacy), ("predecessor.ssz", state), ("validator-registrations.ssz", state.validator_pq_registrations), ("builder-registrations.ssz", state.builder_pq_registrations), ("post.ssz", post)]:
        rows[suffix] = write(f"{name}.{suffix}", value)
    (OUT / f"{name}.post.root").write_text("0x" + post.hash_tree_root().hex() + "\n")
    return rows


if __name__ == "__main__":
    report = {"revision": REVISION, "generator": "official pq.upgrade_to_pq", "cases": {"mixed": generate(True), "unregistered": generate(False)}}
    (OUT / "manifest.json").write_text(json.dumps(report, indent=2) + "\n")
