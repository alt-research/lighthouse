#!/usr/bin/env python3
"""Add the complete reviewed EIP-8483 corpus without replacing any fixture."""
import argparse
import hashlib
import io
import json
from pathlib import Path, PurePosixPath
import shutil
import tarfile
import tempfile

BUNDLE = Path(__file__).parent/'source-pinned'/'eip8483-66f143ec'
REVISION = '66f143ec87da07452e3059b0954584014043125e'
ROUTES = {('fork','fork'),('transition','core'),('sanity','blocks')} | {
    ('operations',name) for name in ['validator_pq_registration_request','builder_pq_registration_request',
                                   'builder_exit_request','consolidation_request','withdrawal_request','parent_execution_payload']
}

def digest(data):
    return hashlib.sha256(data).hexdigest()

def verified_files(bundle):
    manifest=json.loads((bundle/'manifest.json').read_text())
    if manifest['revision'] != REVISION or manifest['case_counts'] != {'minimal':44,'mainnet':44}:
        raise ValueError('Unexpected source identity or case inventory')
    for entry in [manifest['source_archive'],manifest['vector_archive']]:
        if digest((bundle/entry['name']).read_bytes()) != entry['sha256']:
            raise ValueError('Archive digest mismatch: '+entry['name'])
    for name, expected in manifest['generator_files'].items():
        if digest((bundle/name).read_bytes()) != expected:
            raise ValueError('Generator digest mismatch: '+name)
    result={}
    with tarfile.open(fileobj=io.BytesIO((bundle/manifest['vector_archive']['name']).read_bytes()),mode='r:gz') as archive:
        for member in archive.getmembers():
            path=PurePosixPath(member.name);parts=path.parts
            if (not member.isfile() or path.is_absolute() or '..' in parts or member.name in result
                or len(parts)!=8 or parts[0]!='tests' or parts[1] not in ['minimal','mainnet']
                or parts[2]!='eip8483' or tuple(parts[3:5]) not in ROUTES
                or parts[5] not in ['pyspec_tests','additional_mainnet']):
                raise ValueError('Unexpected or duplicate vector member: '+member.name)
            data=archive.extractfile(member).read()
            if digest(data) != manifest['files'].get(member.name):
                raise ValueError('Vector digest mismatch: '+member.name)
            result[member.name]=data
    if result.keys()!=manifest['files'].keys():raise ValueError('Missing vector members')
    for preset, expected in manifest['case_counts'].items():
        cases={name[len('tests/'+preset+'/eip8483/'):].removesuffix('/pre.ssz_snappy')
               for name in result if name.startswith('tests/'+preset+'/') and name.endswith('/pre.ssz_snappy')}
        if len(cases)!=expected or cases!=manifest['cases'][preset].keys():
            raise ValueError('Incomplete native case inventory: '+preset)
        for route, count in manifest['handlers'][preset].items():
            if sum(case.startswith(route+'/') for case in cases)!=count:
                raise ValueError('Incomplete native handler inventory: '+route)
    return result

def install(bundle, output):
    files=verified_files(bundle)  # Authenticate the entire corpus before touching the tree.
    output.mkdir(parents=True,exist_ok=True)
    for preset in ['minimal','mainnet']:
        target=output/'tests'/preset/'eip8483'
        expected={name[len('tests/'+preset+'/eip8483/'):]:data for name,data in files.items() if name.startswith('tests/'+preset+'/')}
        if target.exists():
            actual={p.relative_to(target).as_posix():p.read_bytes() for p in target.rglob('*') if p.is_file()}
            if actual!=expected:raise ValueError('Refusing to replace an existing EIP-8483 corpus: '+str(target))
    with tempfile.TemporaryDirectory(prefix='.eip8483-stage-',dir=output.parent) as temporary:
        stage=Path(temporary)
        for name,data in files.items():
            p=stage/name;p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(data)
        added=[]
        try:
            for preset in ['minimal','mainnet']:
                target=output/'tests'/preset/'eip8483'
                if target.exists():continue  # Already verified as byte-identical above.
                target.parent.mkdir(parents=True,exist_ok=True)
                (stage/'tests'/preset/'eip8483').rename(target)
                added.append(target)
        except BaseException:
            for target in reversed(added):shutil.rmtree(target)
            raise
    print('Installed 88 real-BLS native EIP-8483 cases with independent state roots; no existing fixture replaced.')

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,default=Path(__file__).parent/'consensus-spec-tests')
    parser.add_argument('--verify-only',action='store_true')
    args=parser.parse_args()
    if args.verify_only:print('Verified',len(verified_files(BUNDLE)),'source-pinned EIP-8483 files.')
    else:install(BUNDLE,args.output)
