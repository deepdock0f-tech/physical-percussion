import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from why import R,sr0,REF
from feat import load,cut
from envon import env
from roomlib import addroom
for s in ('piccolo','5in','6.5in'):
  x=cut(R,sr0,REF[(s,'off')],0.1); o=[f'ref {env(sr0,x,2000,8000).max()-env(sr0,x,150,400).max():+.1f}']
  for d in sys.argv[1:]:
    sr,x=load(f'{d}/sd_{s}_off.wav'); x=cut(addroom(sr,x),sr,0,0.1); o.append(f'{d[5:]} {env(sr,x,2000,8000).max()-env(sr,x,150,400).max():+.1f}')
  print(s,' '.join(o))
