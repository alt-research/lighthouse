from pathlib import Path
import subprocess,os,json,time,hashlib
ENV={**os.environ,'DOCKER_HOST':'unix:///tmp/eth2030-pq-docker.sock'}
ROOT=Path('/tmp/lighthouse-pq-followup-process-v3')
MODES=['gossipsub','waggle','announce-pull','native-el']
def cmd(args):return subprocess.check_output(args,env=ENV,text=True,stderr=subprocess.DEVNULL)
for _ in range(120):
 for name in cmd(['docker','ps','--format','{{.Names}}']).splitlines():
  if not name.startswith(('cl-1-','el-1-')):continue
  try:meta=json.loads(cmd(['docker','inspect',name]))[0]
  except subprocess.CalledProcessError:continue
  for mode in MODES:
   if not any('pq-followup-'+mode in n for n in meta['NetworkSettings']['Networks']):continue
   directory=ROOT/mode/'public-genesis';directory.mkdir(parents=True,exist_ok=True)
   files=['genesis.json'] if name.startswith('el-') else ['genesis.ssz','config.yaml']
   for file in files:
    target=directory/file
    if target.exists():continue
    p=subprocess.run(['docker','cp',name+':/network-configs/'+file,str(target)],env=ENV,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    if p.returncode==0:print(mode,file,hashlib.sha256(target.read_bytes()).hexdigest(),flush=True)
 if all(all((ROOT/mode/'public-genesis'/file).exists() for file in ['genesis.json','genesis.ssz','config.yaml']) for mode in MODES):
  print('All four actual public genesis artifacts retained',flush=True);break
 time.sleep(20)
else:raise SystemExit('bounded artifact collection incomplete')
