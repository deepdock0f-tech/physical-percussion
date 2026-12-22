import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore'); import scipy.io.wavfile as w
from why import R,sr0,REF
from feat import cut
from roomlib import addroom
edges=150*2**(np.arange(0,17)/6)
def sixth(sr,x):
    F=np.abs(np.fft.rfft(x*np.hanning(len(x))))**2; f=np.fft.rfftfreq(len(x),1/sr)
    b=np.array([10*np.log10(F[(f>=edges[i])&(f<edges[i+1])].sum()) for i in range(len(edges)-1)]); return b-b.max()
print('1/6 oct from            ', ' '.join(f'{e:4.0f}' for e in edges[:-1]))
for s in ('piccolo','5in','6.5in'):
  for sn in ('off','on'):
    r=sixth(sr0,cut(R,sr0,REF[(s,sn)],0.45)); print(f'ref {s:7s} {sn:3s}        ',' '.join(f'{v:4.0f}' for v in r))
    for d in sys.argv[1:]:
        sr,y=w.read(f'{d}/sd_{s}_{sn}.wav'); y=addroom(sr,y.astype(float))[:int(.45*sr)]; m=sixth(sr,y)
        print(f'{d[-6:]:6s} {s:7s} {sn:3s} |d|{np.mean(np.abs(m-r)):4.1f}',' '.join(f'{v:4.0f}' for v in m))
