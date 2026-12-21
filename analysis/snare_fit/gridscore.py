import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings, glob; warnings.filterwarnings('ignore')
from why import R,sr0,REF
from feat import load,cut
from envon import env
from roomlib import addroom
from gain import BANDS
def g(get):
  o=[]
  for lo,hi in BANDS:
    sr,x=get('off'); a=10*np.log10(np.mean(10**(env(sr,x,lo,hi)[5:]/10)))
    sr,y=get('on'); b=10*np.log10(np.mean(10**(env(sr,y,lo,hi)[5:]/10)))
    o.append(b-a)
  return np.array(o)
for s in ('piccolo','5in','6.5in'):
  r=g(lambda sn:(sr0,cut(R,sr0,REF[(s,sn)],0.1)))
  res=[]
  for d in sorted(glob.glob(f'/tmp/g_{s}_*')):
    m=g(lambda sn,d=d:(lambda sr,x:(sr,cut(addroom(sr,x),sr,0,0.1)))(*load(f'{d}/sd_{s}_{sn}.wav')))
    res.append((np.sqrt(np.mean((m-r)**2)),d.split(f'{s}_')[1],m))
  print(s,'ref',np.round(r,1))
  for e,k,m in sorted(res,key=lambda t:t[0]): print(f'   {k:12s} err {e:5.1f}',np.round(m,1))
