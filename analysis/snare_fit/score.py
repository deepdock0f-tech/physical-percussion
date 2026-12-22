import sys, os, subprocess, itertools, json
sys.path.insert(0,'/home/user/scratch')
from feat import *
from third import third
from concurrent.futures import ThreadPoolExecutor
BIN='/home/user/physical-percussion/target/release/sd_measure'
REF={('piccolo','off'):0.04,('5in','off'):1.13,('6.5in','off'):2.285,('piccolo','on'):3.35,('5in','on'):4.345,('6.5in','on'):5.35}
sr0,X0=load('/home/user/ref/snare.wav')
def prof(seg,sr):
  fc,o=third(seg,sr,0,0.15); o=o-o[(fc>180)&(fc<300)].max()
  m=(fc>=150)&(fc<=13000); F=feats(seg,sr)
  return dict(third=o[m],t20=F['t20_ms'],bt=F['band_t20_ms'][:7],c=[F['cent_0-20'],F['cent_20-60'],F['cent_60-150'],F['cent_150-300']])
REFP={k:prof(cut(X0,sr0,t),sr0) for k,t in REF.items()}
def score(P,R):
  s_sp=np.sqrt(np.mean((P['third']-R['third'])**2))
  s_t=np.sqrt(np.mean((20*np.log10(np.maximum(P['bt'],5)/R['bt']))**2))   # dB-ish ratio of band decay
  s_c=np.sqrt(np.mean((1200*np.log2(np.array(P['c'])/np.array(R['c'])))**2))/100  # semitones
  return s_sp, s_t, s_c
def run(env, tag, sizes=('5in','6.5in','piccolo')):
  d=f'/tmp/score/{tag}'; os.makedirs(d,exist_ok=True)
  e=dict(os.environ); e.update({k:str(v) for k,v in env.items()}); e['SD_ONLY']=','.join(sizes)
  out=subprocess.run([BIN,'--wav',d],env=e,capture_output=True,text=True).stdout
  res={}
  for n in sizes:
    for t in ('off','on'):
      s2,y=load(f'{d}/sd_{n}_{t}.wav'); res[(n,t)]=score(prof(cut(y,s2,0.02,0.98),s2),REFP[(n,t)])
  return env,res,out
def fmt(res):
  on=np.mean([res[k] for k in res if k[1]=='on'],0); off=np.mean([res[k] for k in res if k[1]=='off'],0)
  return f"ON sp {on[0]:.1f}dB dec {on[1]:.1f}dB cent {on[2]:.1f}st | OFF sp {off[0]:.1f} dec {off[1]:.1f} cent {off[2]:.1f}", on.sum()+off.sum()
if __name__=='__main__':
  base=json.loads(sys.argv[1]); grid=json.loads(sys.argv[2])
  keys=list(grid); combos=[dict(base,**dict(zip(keys,v))) for v in itertools.product(*[grid[k] for k in keys])]
  rows=[]
  with ThreadPoolExecutor(4) as ex:
    for env,res,out in ex.map(lambda c: run(c[1],f'c{c[0]}'), enumerate(combos)):
      t,tot=fmt(res); rows.append((tot,{k:env[k] for k in keys})); print({k:env[k] for k in keys}, t, f'total {tot:.1f}', flush=True)
  rows.sort(key=lambda r:r[0]); print('BEST', rows[:3])
