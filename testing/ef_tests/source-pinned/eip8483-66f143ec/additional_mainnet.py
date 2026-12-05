"""Add actual mainnet-churn inputs using unmodified selected official functions."""
from pathlib import Path
import sys
import snappy
from eth_consensus_specs.eip8483 import mainnet as spec
from eth_consensus_specs.utils import bls
from eth_consensus_specs.test.helpers.genesis import create_genesis_state
from eth_consensus_specs.test.helpers.withdrawals import set_compounding_withdrawal_credential
from eth_consensus_specs.test.eip8483.block_processing.test_process_validator_pq_registration_request import prepare_validator_pq_registration_request
from eth_consensus_specs.test.eip8483.block_processing.test_process_parent_execution_payload import run_parent_execution_requests_processing
from eth_consensus_specs.test.electra.block_processing.test_process_consolidation_request import run_consolidation_processing

OUT = Path(sys.argv[1]) / 'mainnet' / 'eip8483'
assert bls.bls_active
# Activation epochs select the EIP-8483 genesis test profile; every mainnet
# balance/churn constant is retained without overrides.
spec.config = spec.config._replace(**{k:0 for k in ['ALTAIR_FORK_EPOCH','BELLATRIX_FORK_EPOCH','CAPELLA_FORK_EPOCH','DENEB_FORK_EPOCH','ELECTRA_FORK_EPOCH','FULU_FORK_EPOCH','GLOAS_FORK_EPOCH','EIP8483_FORK_EPOCH']})
amount = int(spec.MAX_EFFECTIVE_BALANCE_ELECTRA)
base = create_genesis_state(spec,[amount]*1024,spec.MIN_ACTIVATION_BALANCE)
existing = {bytes(v.pubkey) for v in base.validators}
for i in range(8224-1024):
    key=bls.SkToPk(987654321+i)
    assert key not in existing
    existing.add(key)
    spec.add_validator_to_registry(base,key,spec.COMPOUNDING_WITHDRAWAL_PREFIX+bytes(11)+bytes([0x55])*20,amount)
    base.validators[-1].activation_eligibility_epoch=spec.GENESIS_EPOCH
    base.validators[-1].activation_epoch=spec.GENESIS_EPOCH
base.slot=int(spec.config.SHARD_COMMITTEE_PERIOD)*int(spec.SLOTS_PER_EPOCH)
assert len(base.validators)==8224
assert spec.get_consolidation_churn_limit(base)>0
source_address=bytes([0x22])*20
set_compounding_withdrawal_credential(spec,base,0,address=source_address)
set_compounding_withdrawal_credential(spec,base,1)

def write_case(handler,name,generator):
    dest=OUT/'operations'/handler/'additional_mainnet'/name
    dest.mkdir(parents=True,exist_ok=True)
    for field,value in generator:
        if value is None: continue
        p=dest/(field+'.ssz_snappy')
        data=snappy.compress(value.encode_bytes())
        if p.exists() and p.read_bytes()!=data:raise ValueError('Refusing nonidentical oracle replacement: '+str(p))
        p.write_bytes(data)

state=base.copy()
for index,byte in [(0,0x33),(1,0x44)]:
    spec.process_validator_pq_registration_request(state,prepare_validator_pq_registration_request(spec,state,index,bytes([byte])*64))
request=spec.ConsolidationRequest(source_address=source_address,source_pubkey=state.validators[0].pubkey,target_pubkey=state.validators[1].pubkey)
write_case('consolidation_request','mainnet_consolidation_removes_only_source_registration',run_consolidation_processing(spec,state,request))
assert state.validators[0].exit_epoch!=spec.FAR_FUTURE_EPOCH
assert [int(r.validator_index) for r in state.validator_pq_registrations]==[1]

state=base.copy()
requests=spec.ExecutionRequests(consolidations=[request],validator_pq_registrations=[prepare_validator_pq_registration_request(spec,state,0,bytes([0x33])*64)])
write_case('parent_execution_payload','mainnet_parent_consolidation_precedes_registration',run_parent_execution_requests_processing(spec,state,requests))
assert state.validators[0].exit_epoch!=spec.FAR_FUTURE_EPOCH
assert len(state.validator_pq_registrations)==0
print('Generated two additional real mainnet-churn cases with 8,224 native BLS validators.')
