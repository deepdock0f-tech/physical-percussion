import sys, os, subprocess, itertools, json
sys.path.insert(0,'/home/user/scratch')
from feat import *
from concurrent.futures import ThreadPoolExecutor
BIN='/home/user/physical-percussion/target/release/sd_measure'
def run(env, tag, size='5in'):
  d=f'/tmp/scan/{tag}'; os.makedirs(d,exist_ok=True)
  e=dict(os.environ); e.update({k:str(v) for k,v in env.items()}); e['SD_ONLY']=size
  subprocess.run([BIN,'--wav',d],env=e,capture_output=True)
  out={}
  for t in ('off','on'):
    s2,y=load(f'{d}/sd_{size}_{t}.wav'); out[t]=feats(cut(y,s2,0.02,0.98),s2)
  return env,out
def summarize(F):
  return f"t20 {F['t20_ms']:.0f} c0 {F['cent_0-20']:.0f} c20 {F['cent_20-60']:.0f} c60 {F['cent_60-150']:.0f} bands {np.round(F['bands'][[0,2,3,4,5,6]],0)} T20 {np.round(F['band_t20_ms'][[1,3,5,6]],0)}"
if __name__=='__main__':
  base=json.loads(sys.argv[1]); grid=json.loads(sys.argv[2])
  keys=list(grid); combos=[dict(base,**dict(zip(keys,v))) for v in itertools.product(*[grid[k] for k in keys])]
  with ThreadPoolExecutor(4) as ex:
    for env,out in ex.map(lambda c: run(c[1],f'c{c[0]}'), enumerate(combos)):
      print({k:env[k] for k in keys}, 'ON', summarize(out['on']), flush=True)
