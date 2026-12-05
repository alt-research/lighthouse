"""Independent current-profile limits; selected old profile rejects builder count 17."""
from pathlib import Path
from eth_consensus_specs.eip8483 import minimal as spec
OUT=Path(__file__).parent

def freeze(name,data):
    p=OUT/name
    if p.exists() and p.read_bytes()!=data:raise ValueError('Refusing nonidentical oracle replacement: '+name)
    p.write_bytes(data)

record=spec.BuilderPQRegistrationRequest(source_address=bytes([0x11])*20,builder_pubkey=bytes([0x22])*48,pq_data=bytes([0x33])*32)
for count in [16,17,1024]:
    value=spec.ExecutionRequests(builder_pq_registrations=[record]*count)
    spec.verify_execution_requests_limits(value)
    freeze(f'builders-{count}.ssz',value.encode_bytes())
    freeze(f'builders-{count}.root',('0x'+value.hash_tree_root().hex()+'\n').encode())
invalid=value.encode_bytes()+record.encode_bytes()
decoded=spec.ExecutionRequests.decode_bytes(invalid)
try:spec.verify_execution_requests_limits(decoded)
except spec.GossipReject as error:
    assert str(error)=="too many builder PQ registration requests"
else:raise AssertionError('Official current verifier must reject 1,025 builder requests')
freeze('builders-1025.invalid.ssz',invalid)
print('Pinned current 2f2bf7128c limits: 16/17/1024 accepted, 1025 rejected.')
