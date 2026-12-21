import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from why import R,sr0,REF
from feat import load,cut
from envon import env
from roomlib import addroom
BANDS=((1000,2000),(2000,4000),(4000,8000))
def g(get):
  o=[]
  for lo,hi in BANDS:
    sr,x=get('off'); a=10*np.log10(np.mean(10**(env(sr,x,lo,hi)[5:]/10)))
    sr,y=get('on'); b=10*np.log10(np.mean(10**(env(sr,y,lo,hi)[5:]/10)))
    o.append(b-a)
  return o
print('snares on minus off, 10-50 ms, bands',BANDS)
for s in ('piccolo','5in','6.5in'):
  o=[('ref',g(lambda sn:(sr0,cut(R,sr0,REF[(s,sn)],0.1))))]
  for d in sys.argv[1:]:
    o.append((d[5:],g(lambda sn,d=d:(lambda sr,x:(sr,cut(addroom(sr,x),sr,0,0.1)))(*load(f'{d}/sd_{s}_{sn}.wav')))))
  print(f'{s:8s}',' | '.join(f'{k}: '+' '.join(f'{v:+5.1f}' for v in vals) for k,vals in o))
