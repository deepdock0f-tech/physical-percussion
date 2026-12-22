import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from feat import load,cut
from why import R,sr0,REF
def track(sr,x):
  out=[]
  for t in (0.005,0.015,0.025,0.04,0.06,0.08,0.12,0.16):
    w=int(0.02*sr); a=int(t*sr); q=x[a:a+w]*np.hanning(w); X=np.abs(np.fft.rfft(q,1<<16)); f=np.fft.rfftfreq(1<<16,1/sr)
    m=(f>150)&(f<450); out.append(f[m][np.argmax(X[m])])
  return out
print('t(ms)        5   15   25   40   60   80  120  160 (20 ms windows from t)')
for sn in ('off','on'):
  for s in ('piccolo','5in','6.5in'):
    print(f'ref {s:7s} {sn:3s}',' '.join(f'{v:4.0f}' for v in track(sr0,cut(R,sr0,REF[(s,sn)],0.6))))
    sr,x=load(f'/tmp/v3/sd_{s}_{sn}.wav'); print(f'v3  {s:7s} {sn:3s}',' '.join(f'{v:4.0f}' for v in track(sr,cut(x,sr,0,0.6))))
