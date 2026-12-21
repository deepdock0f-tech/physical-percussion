import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings, os; warnings.filterwarnings('ignore')
from feat import load,cut
from why import R,sr0,REF
from roomlib import addroom
from third import third
FC=(200,250,315,400,500,630,800,1000,1250,1600,2000,2500,3150,4000,5000,6300,8000,10000,12500)
def spec(sr,x,a,b):
  fc,t=third(x,sr,a,b); ref=10*np.log10(np.sum(10**(t[(fc>=150)&(fc<800)]/10)))
  return np.array([t[np.argmin(abs(fc-f))]-ref for f in FC])
if __name__=='__main__':
  a,b=float(sys.argv[1]),float(sys.argv[2]); sn=sys.argv[3]; dirs=sys.argv[4:]
  print(f'{"":14s}'+' '.join(f'{f/1000 if f>=1000 else f:>5}' for f in FC))
  for s in ('piccolo','5in','6.5in'):
    r=spec(sr0,cut(R,sr0,REF[(s,sn)],0.6),a,b); print(f'ref {s:10s}'+' '.join(f'{v:5.0f}' for v in r))
    for d in dirs:
      sr,x=load(f'{d}/sd_{s}_{sn}.wav'); x=addroom(sr,x); m=spec(sr,cut(x,sr,0,0.6),a,b)
      k=np.array(FC)<=float(os.environ.get('FMAX','1e9')); print(f'{d[-10:]:14s}'+' '.join(f'{v:5.0f}' for v in m-r)+f'   | mean|d| {np.mean(np.abs(m-r)[k]):.1f}')
