"""Bounded owned PQ network and offline signer-history recovery controls."""
import os, subprocess, json, time, urllib.request, hashlib, shutil, sqlite3
from pathlib import Path
ENV = {**os.environ, 'DOCKER_HOST': 'unix:///tmp/eth2030-pq-docker.sock'}
SOURCE = '3ba59e319b2f27d3a3281494370189828ba90b0b'
IMAGE = 'lighthouse:pq-followup-3ba59e319'
ROOT = Path('/Users/fy/Projects/lighthouse-pq-compatibility/scripts/local_testnet/pq-devnet-2')
OUT = Path('/tmp/lighthouse-pq-followup-process-v3'); OUT.mkdir(exist_ok=True)
RECOVERY = Path('/Users/fy/Projects/lighthouse-waggle/target/review-artifacts') / SOURCE / 'recovery-control-v3'
PACKAGE = '/tmp/eth2030-pq-ethereum-package'
def cmd(args): return subprocess.check_output(args, env=ENV, text=True, stderr=subprocess.STDOUT)
def get(url): return json.load(urllib.request.urlopen(url, timeout=8))
def digest(path): return hashlib.sha256(Path(path).read_bytes()).hexdigest()
def observe(endpoints):
    rows = []
    for endpoint in endpoints:
        head = get(endpoint + '/eth/v1/beacon/headers/head')
        finality = get(endpoint + '/eth/v1/beacon/states/head/finality_checkpoints')
        rows.append({'time': int(time.time()), 'slot': int(head['data']['header']['message']['slot']), 'root': head['data']['root'], 'optimistic': head.get('execution_optimistic'), 'finality': finality['data']})
    return rows

def wait_finality(endpoints, directory, target):
    for _ in range(100):
        rows = observe(endpoints)
        with (directory / 'observations.jsonl').open('a') as stream: stream.write(json.dumps(rows) + '\n')
        print(directory.name, [(r['slot'], r['finality']['finalized']['epoch']) for r in rows], flush=True)
        if all(r['slot'] >= 32 and int(r['finality']['finalized']['epoch']) >= target and r['optimistic'] is False for r in rows) and len({r['finality']['finalized']['root'] for r in rows}) == 1:
            return rows
        time.sleep(8)
    raise RuntimeError('bounded finality deadline not met')

def database_snapshot(path):
    with sqlite3.connect(f'file:{path}?mode=ro', uri=True) as db:
        return {'registered_keys': db.execute('SELECT count(*) FROM validators').fetchone()[0], 'ready_keys': db.execute('SELECT count(*) FROM xmss_signing_history').fetchone()[0], 'reserved_leaves': db.execute('SELECT count(*) FROM signed_leaves').fetchone()[0], 'history_roots': [r[0] for r in db.execute('SELECT DISTINCT hex(genesis_validators_root) FROM xmss_signing_history')]}

def recovery_control(enclave, endpoints, directory, previous):
    """Retire original signer, reject keystore-only, restore complete SQLite."""
    names = cmd(['docker', 'ps', '--format', '{{.Names}}']).splitlines()
    original = next(name for name in names if name.startswith('vc-1-') and enclave in cmd(['docker', 'inspect', name, '--format', '{{json .NetworkSettings.Networks}}']))
    metadata = json.loads(cmd(['docker', 'inspect', original]))[0]
    network = next(name for name in metadata['NetworkSettings']['Networks'] if enclave in name)
    args = [arg for arg in metadata['Args'] if arg != '--initialize-unused-pq-keys']
    keydir = next(arg.split('=', 1)[1] for arg in args if arg.startswith('--validators-dir='))
    assert keydir == '/validator-keys/pq-keys/keys'
    cmd(['docker', 'stop', '--time', '30', original])
    assert not json.loads(cmd(['docker', 'inspect', original]))[0]['State']['Running']
    RECOVERY.mkdir(parents=True, exist_ok=False)
    source_copy = RECOVERY / 'original-offline'
    cmd(['docker', 'cp', original + ':/validator-keys/pq-keys', str(source_copy)])
    source_db = source_copy / 'keys/slashing_protection.sqlite'
    assert source_db.exists()
    # The old process is stopped. Normalize a complete offline DB (including any WAL).
    with sqlite3.connect(source_db) as db: db.execute('PRAGMA wal_checkpoint(TRUNCATE)')
    before = database_snapshot(source_db)
    assert before['ready_keys'] == 64 and before['reserved_leaves'] > 0, before
    destination = RECOVERY / 'replacement'
    shutil.copytree(source_copy, destination)
    for path in (destination / 'keys').glob('slashing_protection.sqlite*'): path.unlink()
    missing = 'pq-followup-missing-history'
    restored = 'pq-followup-restored-history'
    telemetry_env = [argument for value in metadata['Config']['Env'] if value.startswith('OTEL_') for argument in ['--env', value]]
    def start(name, restore=False):
        selected_args = [arg for arg in args if not (restore and arg == '--init-slashing-protection')]
        return cmd(['docker', 'run', '-d', '--name', name, '--network', network, '--volumes-from', original + ':ro', '-v', str(destination) + ':/validator-keys/pq-keys', *telemetry_env, '--entrypoint', 'lighthouse', IMAGE, *selected_args]).strip()
    result = {'original_signer_stopped_before_copy': True, 'unused_key_exception_used_on_replacement': False, 'restored_signer_initialization_flags': [], 'before': before, 'offline_database_sha256': digest(source_db)}
    try:
        start(missing)
        for _ in range(60):
            state = json.loads(cmd(['docker', 'inspect', missing]))[0]['State']
            if not state['Running']: break
            time.sleep(2)
        else: raise RuntimeError('keystore-only replacement did not refuse startup')
        data = cmd(['docker', 'logs', missing]); (directory / 'missing-history-vc.log').write_text(data)
        assert state['ExitCode'] != 0 and 'MissingXmssSigningHistory' in data, data[-1500:]
        failed_db = destination / 'keys/slashing_protection.sqlite'
        failed_snapshot = database_snapshot(failed_db)
        assert failed_snapshot['reserved_leaves'] == 0 and failed_snapshot['ready_keys'] == 0
        result['keystore_only_refused'] = True; result['missing_history_exit_code'] = state['ExitCode']; result['keystore_only_database'] = failed_snapshot
        cmd(['docker', 'rm', missing])
        for path in (destination / 'keys').glob('slashing_protection.sqlite*'): path.unlink()
        shutil.copy2(source_db, failed_db)
        assert digest(failed_db) == digest(source_db)
        start(restored, restore=True)
        target = int(previous[0]['finality']['finalized']['epoch']) + 2
        result['final_observation'] = wait_finality(endpoints, directory, target)
        cmd(['docker', 'stop', '--time', '30', restored])
        data = cmd(['docker', 'logs', restored]); (directory / 'restored-history-vc.log').write_text(data)
        after = database_snapshot(failed_db)
        assert after['ready_keys'] == before['ready_keys'] and after['reserved_leaves'] > before['reserved_leaves'], after
        with sqlite3.connect(source_db) as db: original_rows = set(db.execute('SELECT validator_id, leaf_index, hex(signing_root) FROM signed_leaves'))
        with sqlite3.connect(failed_db) as db: restored_rows = set(db.execute('SELECT validator_id, leaf_index, hex(signing_root) FROM signed_leaves'))
        assert original_rows.issubset(restored_rows)
        result.update({'after': after, 'all_original_reservations_retained': True, 'new_reservations_created': len(restored_rows - original_rows), 'passed': True})
        return result
    finally:
        for name in [missing, restored]:
            subprocess.run(['docker', 'rm', '-f', name], env=ENV, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

version = cmd(['docker', 'run', '--rm', '--entrypoint', 'lighthouse', IMAGE, '--version'])
assert SOURCE[:7] in version
image_id = cmd(['docker', 'image', 'inspect', IMAGE, '--format', '{{.Id}}']).strip()
for mode in ['gossipsub', 'waggle', 'announce-pull', 'native-el']:
    enclave = 'pq-followup-' + mode
    directory = OUT / mode; directory.mkdir(exist_ok=False)
    argsfile = ROOT / ('smoke.yaml' if mode in ['gossipsub', 'native-el'] else mode + '.yaml')
    # Keep the source recipe byte-identical; replace only the run's image tag in a retained copy.
    actual_args = directory / 'args.yaml'
    config = argsfile.read_text().replace('lighthouse:pq-devnet-2-minimal', IMAGE)
    if mode == 'native-el':
        config = config.replace('    el_image: ethereum/client-go:stable', '    el_image: eth2030:pq-followup-1ab9eae6\n    el_extra_params:\n      - --rpc.allow-insecure')
    actual_args.write_text(config)
    record = {'source_revision': SOURCE, 'version': version.splitlines(), 'image_id': image_id, 'mode': mode, 'enclave': enclave, 'package': '85627e652359da1fb019c4a71861c4b5eb2a3bb6', 'source_config_sha256': digest(argsfile), 'actual_config_sha256': digest(actual_args), 'explicit_sdk_leaf_exception': True, 'explicit_unused_fixture_key_initialization': True, 'fixture_scope': 'Disposable pregenerated public test keys in isolated owned networks; reused test identities are not globally unused production keys and do not qualify key security', 'resource_check': False, 'resource_scope': 'shared local 4 CPU/10 GiB VM; not public scale acceptance', 'started': int(time.time()), 'passed': False}
    if mode == 'native-el':
        record['el_source_revision'] = '1ab9eae660d5f8c36f4bcb15078ccdfc686442d3'
        record['el_image_id'] = cmd(['docker', 'image', 'inspect', 'eth2030:pq-followup-1ab9eae6', '--format', '{{.Id}}']).strip()
        record['el_scope'] = 'Ordinary Engine control with unchanged package genesis; optional PROOF and aggregation not activated'
    try:
        print(mode, 'starting', flush=True)
        with (directory / 'launch.log').open('w') as stream:
            subprocess.run(['kurtosis', 'run', '--resource-check=false', '--enclave', enclave, PACKAGE, '--args-file', str(actual_args)], env=ENV, stdout=stream, stderr=subprocess.STDOUT, check=True, timeout=600)
        endpoints = [cmd(['kurtosis', 'port', 'print', enclave, 'cl-' + str(i) + '-lighthouse-geth', 'http']).strip() for i in [1, 2]]
        record['profiles'] = [{key: get(endpoint + path) for key, path in [('genesis', '/eth/v1/beacon/genesis'), ('validator0', '/eth/v1/beacon/states/head/validators/0'), ('spec', '/eth/v1/config/spec'), ('version', '/eth/v1/node/version')]} for endpoint in endpoints]
        record['final_observation'] = wait_finality(endpoints, directory, 2)
        if mode == 'gossipsub': record['recovery'] = recovery_control(enclave, endpoints, directory, record['final_observation'])
        record['passed'] = True
    except Exception as error:
        record['error'] = str(error)
        raise
    finally:
        metadata = []
        for name in cmd(['docker', 'ps', '-a', '--format', '{{.Names}}']).splitlines():
            if not name.startswith(('cl-', 'vc-', 'el-')): continue
            item = json.loads(cmd(['docker', 'inspect', name]))[0]
            if not any(enclave in n for n in item['NetworkSettings']['Networks']): continue
            metadata.append({'name': name, 'image_id': item['Image'], 'path': item['Path'], 'args': item['Args'], 'status': item['State']['Status']})
            logs = cmd(['docker', 'logs', name]); (directory / (name.split('--')[0] + '.log')).write_text(logs)
            if name.startswith('vc-') and 'Failed to read slot clock after trigger' in logs:
                record['passed'] = False; record['error'] = 'pre-genesis clock error'
        record['containers'] = metadata; record['ended'] = int(time.time())
        (directory / 'result.json').write_text(json.dumps(record, indent=2) + '\n')
        print(mode, 'result', record['passed'], record.get('error'), flush=True)
        with (directory / 'cleanup.log').open('w') as stream: subprocess.run(['kurtosis', 'enclave', 'rm', '-f', enclave], env=ENV, stdout=stream, stderr=subprocess.STDOUT, check=True)
    if not record['passed']: raise SystemExit(1)
print('ALL CURRENT PROFILES AND OFFLINE HISTORY RECOVERY PASSED', flush=True)
