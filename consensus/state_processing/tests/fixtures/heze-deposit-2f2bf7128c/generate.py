"""Independent admission vectors from unmodified consensus-specs 2f2bf7128c."""
from pathlib import Path
import hashlib
import json
from eth_consensus_specs.gloas import minimal as gloas
from eth_consensus_specs.heze import minimal as heze
from eth_consensus_specs.test.helpers.genesis import create_genesis_state
from eth_consensus_specs.test.helpers.deposits import build_deposit_data
from eth_consensus_specs.test.helpers.keys import pubkeys, privkeys
from eth_consensus_specs.utils import bls

OUT = Path(__file__).resolve().parent
REVISION = '2f2bf7128c2431f947d4c605fbeda819b9301212'
assert bls.bls_active

def freeze(name, data):
    p = OUT / name
    if p.exists() and p.read_bytes() != data:
        raise ValueError('Refusing to replace a nonidentical oracle: ' + name)
    p.write_bytes(data)

def save(name, value):
    data = value.encode_bytes()
    freeze(name + '.ssz', data)
    freeze(name + '.root', ('0x' + value.hash_tree_root().hex() + '\n').encode())
    return {'sha256': hashlib.sha256(data).hexdigest(), 'root': '0x' + value.hash_tree_root().hex()}

pre = create_genesis_state(gloas, [32_000_000_000] * 16, 32_000_000_000)
pre.slot = 16
pre.validators[0].withdrawal_credentials = bytes([0]) + bytes([19]) * 31
base = heze.upgrade_to_heze(pre)
report = {'revision': REVISION, 'bls': 'real py_arkworks_bls12381', 'cases': {}}
for name, index, prefix, signed, amount in [
    ('new-bls-before-fork', 16, 0, True, 32_000_000_000),
    ('existing-bls-invalid-signature', 0, 0, False, 123),
    ('new-execution-valid', 16, 1, True, 32_000_000_000),
    ('new-execution-invalid', 16, 1, False, 32_000_000_000),
    ('new-compounding-valid', 17, 2, True, 2_048_000_000_000),
]:
    credentials = bytes([prefix]) + bytes(11) + bytes([23]) * 20
    data = build_deposit_data(heze, pubkeys[index], privkeys[index], amount, credentials, signed=signed)
    valid = heze.is_valid_deposit_signature(data.pubkey, data.withdrawal_credentials, data.amount, data.signature)
    assert valid == signed
    deposit = heze.PendingDeposit(pubkey=data.pubkey, withdrawal_credentials=data.withdrawal_credentials,
                                  amount=data.amount, signature=data.signature, slot=0)
    state = base.copy()
    before = save(name + '.pre', state)
    incoming = save(name + '.deposit', deposit)
    heze.apply_pending_deposit(state, deposit)
    if name in ('new-bls-before-fork', 'new-execution-invalid'):
        assert state.encode_bytes() == base.encode_bytes()
    elif index == 0:
        assert state.balances[0] == base.balances[0] + amount
        assert state.validators[0].withdrawal_credentials == base.validators[0].withdrawal_credentials
    else:
        assert len(state.validators) == len(base.validators) + 1
        assert state.validators[-1].pubkey == data.pubkey
    report['cases'][name] = {'signature_valid': valid, 'pre': before, 'deposit': incoming,
                              'post': save(name + '.post', state)}
freeze('manifest.json', (json.dumps(report, indent=2) + '\n').encode())
print(json.dumps({'cases': len(report['cases']), 'revision': REVISION, 'real_bls': True}))
