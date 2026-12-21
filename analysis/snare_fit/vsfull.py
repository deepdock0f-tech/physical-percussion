import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from feat import load,cut
from third import third
FC=(200,250,315,400,500,630,800,1000,1250,1600,2000,2500,3150,4000,5000,6300,8000,10000,12500)
def spec(sr,x,a,b):
  fc,t=third(x,sr,a,b); return np.array([t[np.argmin(abs(fc-f))] for f in FC])
F=sys.argv[1]; Ds=sys.argv[2:]
print(f'{"":20s}'+' '.join(f'{f/1000 if f>=1000 else f:>5}' for f in FC))
for sn in ('off','on'):
  for a,b in ((0,0.02),(0.02,0.06),(0.06,0.3)):
    for s in ('piccolo','5in','6.5in'):
      sr,x=load(f'{F}/sd_{s}_{sn}.wav'); r=spec(sr,cut(x,sr,0,0.6),a,b)
      for d in Ds:
        sr,y=load(f'{d}/sd_{s}_{sn}.wav'); m=spec(sr,cut(y,sr,0,0.6),a,b)
        dd=m-r; print(f'{sn} {a:.2f}-{b:.2f} {s:7s}'+' '.join(f'{v:5.0f}' for v in dd)+f' | {np.mean(np.abs(dd[:17])):.1f}')
