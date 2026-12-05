"""Independent first-FULL-parent validation from unmodified consensus-specs."""
import hashlib
import json
from pathlib import Path
from eth_consensus_specs.gloas import minimal as gloas
from eth_consensus_specs.heze import minimal as heze
from eth_consensus_specs.eip8483 import minimal as eip8483
from eth_consensus_specs.pq import minimal as pq
from eth_consensus_specs.test.helpers.genesis import create_genesis_state

OUT = Path(__file__).parent
REVISION = '2f2bf7128c2431f947d4c605fbeda819b9301212'
pq.config = pq.config._replace(PQ_FORK_EPOCH=2)

def freeze(name, data):
    path = OUT / name
    if path.exists() and path.read_bytes() != data:
        raise ValueError('Refusing to replace a nonidentical oracle: ' + name)
    path.write_bytes(data)

def save(name, value):
    data = value.encode_bytes()
    freeze(name + '.ssz', data)
    freeze(name + '.root', ('0x' + value.hash_tree_root().hex() + '\n').encode())
    return {'sha256': hashlib.sha256(data).hexdigest(), 'root': '0x' + value.hash_tree_root().hex()}

pre = create_genesis_state(gloas, [32_000_000_000] * 16, 32_000_000_000, builder_count=2)
pre.slot = 16
base = pq.upgrade_to_pq(eip8483.upgrade_to_eip8483(heze.upgrade_to_heze(pre)))
requests = pq.ExecutionRequests(
    deposits=[pq.DepositRequest(pubkey=bytes([1])*48, amount=1)],
    withdrawals=[pq.WithdrawalRequest(source_address=bytes([2])*20, validator_pubkey=bytes([3])*48, amount=2)],
    consolidations=[pq.ConsolidationRequest(source_address=bytes([4])*20, source_pubkey=bytes([5])*48, target_pubkey=bytes([6])*48)],
    builder_deposits=[pq.BuilderDepositRequest(pubkey=bytes([7])*48, amount=3)],
    builder_exits=[pq.BuilderExitRequest(source_address=bytes([8])*20, pubkey=bytes([9])*48)],
    validator_pq_registrations=[pq.ValidatorPQRegistrationRequest(source_address=bytes([10])*20, validator_pubkey=bytes([11])*48, pq_data=bytes([12])*64)],
    builder_pq_registrations=[pq.BuilderPQRegistrationRequest(source_address=bytes([13])*20, builder_pubkey=bytes([14])*48, pq_data=bytes([15])*32)],
)
legacy_root = pq.compute_pre_fork_execution_requests_root(requests)
assert legacy_root != requests.hash_tree_root()
report = {'revision':REVISION, 'pq_fork_epoch':2, 'cases':{}}
for name, parent_slot, empty, new_field, committed, expected in [
    ('first-full-skipped-slots', 15, False, None, legacy_root, True),
    ('first-full-wrong-current-root', 15, False, None, requests.hash_tree_root(), False),
    ('first-full-validator-injection', 15, False, 'validator', legacy_root, False),
    ('first-full-builder-injection', 15, False, 'builder', legacy_root, False),
    ('first-full-exit-injection', 15, False, 'exit', legacy_root, False),
    ('post-fork-full', 16, False, None, requests.hash_tree_root(), True),
    ('post-fork-wrong-legacy-root', 16, False, None, legacy_root, False),
    ('empty-parent-nonempty-requests', 15, True, None, legacy_root, False),
    ('empty-parent-empty-requests', 15, True, 'empty', legacy_root, True),
]:
    state = base.copy()
    state.slot = 48
    state.latest_execution_payload_bid.slot = parent_slot
    state.latest_execution_payload_bid.block_hash = bytes([77])*32
    state.latest_execution_payload_bid.execution_requests_root = committed
    incoming = requests.copy()
    if new_field == 'validator': incoming.validator_preregistrations.append(pq.ValidatorPreregistrationRequest(pubkey=bytes([21])*32))
    if new_field == 'builder': incoming.builder_preregistrations.append(pq.BuilderPreregistrationRequest(pubkey=bytes([22])*32))
    if new_field == 'exit': incoming.voluntary_exits.append(pq.VoluntaryExitRequest(pubkey=bytes([23])*32))
    if new_field == 'empty': incoming = pq.ExecutionRequests()
    block = pq.BeaconBlock(slot=48)
    block.body.parent_execution_requests = incoming
    block.body.signed_execution_payload_bid.message.parent_block_hash = bytes([78 if empty else 77])*32
    record = {'parent_slot':parent_slot, 'child_parent_hash':'0x'+bytes(block.body.signed_execution_payload_bid.message.parent_block_hash).hex(), 'accepted':expected,
              'requests':save(name+'.requests', incoming), 'bid':save(name+'.bid', state.latest_execution_payload_bid)}
    try:
        pq.process_parent_execution_payload(state, block)
        accepted = True
    except AssertionError:
        accepted = False
    assert accepted == expected, (name, accepted, expected)
    report['cases'][name] = record
freeze('manifest.json',(json.dumps(report,indent=2)+'\n').encode())
print(json.dumps({'cases':len(report['cases']),'revision':REVISION}))
