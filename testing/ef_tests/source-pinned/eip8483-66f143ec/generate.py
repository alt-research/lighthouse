#!/usr/bin/env python3
"""Regenerate the complete selected EIP-8483 reference corpus with real BLS."""
import argparse
from collections import Counter
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

REVISION = '66f143ec87da07452e3059b0954584014043125e'
BUNDLE = Path(__file__).resolve().parent

def digest(data):
    return hashlib.sha256(data).hexdigest()

def freeze(path, data):
    if path.exists() and path.read_bytes() != data:
        raise ValueError('Refusing to replace a nonidentical frozen artifact: ' + str(path))
    path.write_bytes(data)

def generate(source, source_archive):
    # Verify the actual normative source/helpers, not just an untrusted directory name.
    with tarfile.open(source_archive) as archive:
        for member in archive.getmembers():
            relative = '/'.join(member.name.split('/')[1:])
            if member.isfile() and relative.startswith(('specs/', 'tests/core/pyspec/eth_consensus_specs/test/')):
                if (source / relative).read_bytes() != archive.extractfile(member).read():
                    raise ValueError('Reference source differs from the pinned archive: ' + relative)
    environment = dict(os.environ)
    environment['PYTHONPATH'] = str(source) + os.pathsep + str(source/'tests/core/pyspec')
    with tempfile.TemporaryDirectory(prefix='eip8483-reference-') as temporary:
        output = Path(temporary)/'vectors'
        command = [sys.executable, '-m', 'pytest', str(source/'tests/core/pyspec/eth_consensus_specs/test/eip8483'),
                   '--preset=minimal', '--preset=mainnet', '--fork=eip8483', '--reftests',
                   '--reftests-output='+str(output), '--tb=short', '-q', '-rs']
        subprocess.run(command, env=environment, check=True)
        subprocess.run([sys.executable, str(BUNDLE/'additional_mainnet.py'), str(output)], env=environment, check=True)
        # Import only the independently built official preset types for root commitments.
        sys.path[:0] = [str(source), str(source/'tests/core/pyspec')]
        import snappy
        from eth_consensus_specs.eip8483 import mainnet, minimal
        from eth_consensus_specs.gloas import mainnet as pre_mainnet, minimal as pre_minimal
        from eth_consensus_specs.utils import bls
        assert bls.bls_active
        states = {'minimal':(minimal,pre_minimal), 'mainnet':(mainnet,pre_mainnet)}
        files = {'tests/'+str(p.relative_to(output)):p.read_bytes() for p in output.rglob('*') if p.is_file()}
        cases = {}
        handlers = {}
        for preset, (post_spec, pre_spec) in states.items():
            cases[preset] = {}
            handlers[preset] = Counter()
            for pre in sorted((output/preset/'eip8483').rglob('pre.ssz_snappy')):
                relative = pre.parent.relative_to(output/preset/'eip8483').as_posix()
                runner, handler = relative.split('/')[:2]
                input_spec = pre_spec if runner in ('fork','transition') else post_spec
                post = pre.with_name('post.ssz_snappy')
                cases[preset][relative] = {
                    'pre_fork':'gloas' if runner in ('fork','transition') else 'eip8483',
                    'pre_root':'0x'+input_spec.BeaconState.decode_bytes(snappy.decompress(pre.read_bytes())).hash_tree_root().hex(),
                    'post_root':('0x'+post_spec.BeaconState.decode_bytes(snappy.decompress(post.read_bytes())).hash_tree_root().hex()) if post.exists() else None,
                }
                handlers[preset][runner+'/'+handler] += 1
            assert len(cases[preset]) == 44, (preset, len(cases[preset]))
        archive_data = io.BytesIO()
        with gzip.GzipFile(fileobj=archive_data,mode='wb',mtime=0,filename='') as compressed:
            with tarfile.open(fileobj=compressed,mode='w') as archive:
                for name, data in sorted(files.items()):
                    info = tarfile.TarInfo(name);info.size=len(data);info.mode=0o644;info.mtime=0
                    archive.addfile(info,io.BytesIO(data))
        vectors = archive_data.getvalue()
        source_data = source_archive.read_bytes()
        report = {
            'revision':REVISION, 'bls':'real py_arkworks_bls12381',
            'upstream_generated_cases':86,
            'upstream_minimal_only_scenarios':{
                'process_consolidation_request__removes_source_pq_registration':'need sufficient consolidation churn limit',
                'process_parent_execution_payload__consolidation_and_source_pq_registration':'need sufficient consolidation churn limit',
            },
            'additional_mainnet_cases':2, 'additional_mainnet_validators':8224,
            'source_archive':{'name':'consensus-specs-66f143ec.tar.gz','sha256':digest(source_data)},
            'vector_archive':{'name':'vectors.tar.gz','sha256':digest(vectors)},
            'generator_files':{name:digest((BUNDLE/name).read_bytes()) for name in ['generate.py','additional_mainnet.py']},
            'generated_pyspec':{str(p.relative_to(source)):digest(p.read_bytes()) for p in sorted((source/'tests/core/pyspec/eth_consensus_specs').glob('*/*.py')) if p.name in ('mainnet.py','minimal.py')},
            'case_counts':{preset:len(entries) for preset,entries in cases.items()},
            'handlers':{preset:dict(counts) for preset,counts in handlers.items()},
            'cases':cases, 'files':{name:digest(data) for name,data in sorted(files.items())},
        }
        freeze(BUNDLE/'consensus-specs-66f143ec.tar.gz',source_data)
        freeze(BUNDLE/'vectors.tar.gz',vectors)
        freeze(BUNDLE/'manifest.json',(json.dumps(report,indent=2,sort_keys=True)+'\n').encode())
        print(json.dumps({'revision':REVISION,'cases':report['case_counts'],'files':len(files),'vector_bytes':len(vectors)}))

if __name__ == '__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source',required=True,type=Path)
    parser.add_argument('--source-archive',required=True,type=Path)
    args=parser.parse_args()
    generate(args.source.resolve(),args.source_archive.resolve())
