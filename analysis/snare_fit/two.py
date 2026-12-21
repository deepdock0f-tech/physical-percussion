import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from why import R,sr0,REF
from feat import load,cut
from envon import env
from roomlib import addroom
def m(get):
  sr,x=get('off'); lo=env(sr,x,LO[0],LO[1]).max(); a=env(sr,x,2000,8000).max()-lo
  sr,y=get('on'); b=env(sr,y,2000,8000)[5:].mean()-lo
  return a,b
import os
LO=tuple(float(v) for v in os.environ.get("LO","150,400").split(","))
rows={}
for s in ('piccolo','5in','6.5in'):
  o=[('ref',m(lambda sn:(sr0,cut(R,sr0,REF[(s,sn)],0.1))))]
  for d in sys.argv[1:]:
    o.append((d[5:],m(lambda sn,d=d:(lambda sr,x:(sr,cut(addroom(sr,x),sr,0,0.1)))(*load(f'{d}/sd_{s}_{sn}.wav')))))
  print(f'{s:8s}',' | '.join(f'{k}: attack {a:+.1f} buzz {b:+.1f}' for k,(a,b) in o))
