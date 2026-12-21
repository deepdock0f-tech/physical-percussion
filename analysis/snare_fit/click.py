import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore'); import scipy.io.wavfile as w
from why import R,sr0,REF
from feat import cut
from roomlib import addroom
from scipy.signal import butter,sosfiltfilt
def E(sr,x,a,b,lo,hi):
    y=sosfiltfilt(butter(4,[lo,hi],'bandpass',fs=sr,output='sos'),x); return 10*np.log10((y[int(a*sr):int(b*sr)]**2).sum()+1e-30)
def feats(sr,x):
    x=np.asarray(x,float); o=np.argmax(np.abs(x)>0.1*np.abs(x).max()); x=x[max(0,o-int(0.001*sr)):]
    body=E(sr,x,0.03,0.3,100,10000)
    return [E(sr,x,0,0.005,lo,hi)-body for lo,hi in ((1000,3000),(3000,6000),(6000,12000))]+[E(sr,x,0.005,0.02,lo,hi)-body for lo,hi in ((1000,3000),(3000,6000),(6000,12000))]+[E(sr,x,0,0.005,100,600)-body]
print('energy rel. to the 30-300 ms body (dB):  0-5 ms 1-3k 3-6k 6-12k | 5-20 ms 1-3k 3-6k 6-12k | 0-5 ms 100-600')
for s in ('piccolo','5in','6.5in'):
  for sn in ('off','on'):
    r=feats(sr0,cut(R,sr0,REF[(s,sn)],0.45)); print(f'{s:7s} {sn:3s} ref  ',' '.join(f'{v:5.1f}' for v in r))
    for p in sys.argv[1:]:
        sr,x=w.read(f'{p}/sd_{s}_{sn}.wav'); m=feats(sr,addroom(sr,x.astype(float)))
        print(f'{s:7s} {sn:3s} {p[-5:]:5s}',' '.join(f'{a-b:+5.1f}' for a,b in zip(m,r)))
