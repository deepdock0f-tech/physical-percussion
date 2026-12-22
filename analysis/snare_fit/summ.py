import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from why import R,sr0,REF
from feat import load,cut
from envon import env
from roomlib import addroom
for s in ('piccolo','5in','6.5in'):
  r0=env(sr0,cut(R,sr0,REF[(s,'off')],0.1),2000,8000).max(); r=env(sr0,cut(R,sr0,REF[(s,'on')],0.1),2000,8000)-r0
  out=[f'{s:8s} ref: spike {r[:4].max():+.0f} buzz {r[5:].mean():+.1f}']
  for d in sys.argv[1:]:
    sr,x=load(f'{d}/sd_{s}_off.wav'); m0=env(sr,cut(addroom(sr,x),sr,0,0.1),2000,8000).max()
    sr,x=load(f'{d}/sd_{s}_on.wav'); m=env(sr,cut(addroom(sr,x),sr,0,0.1),2000,8000)-m0
    out.append(f'{d[5:]}: spike {m[:4].max():+.0f} buzz {m[5:].mean():+.1f} rms {np.sqrt(np.mean((m-r)**2)):.1f}')
  print(' | '.join(out))
