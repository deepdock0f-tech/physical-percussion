import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore'); import scipy.io.wavfile as w, os
from why import R,sr0,REF
from feat import cut
from roomlib import addroom
OCT=[(125,250),(250,500),(500,1000),(1000,2000),(2000,4000),(4000,8000),(8000,16000)]
def onset(x): return np.argmax(np.abs(x)>0.1*np.abs(x).max())
def spec(sr,x):
    G=np.abs(np.fft.rfft(x*np.hanning(len(x)),n=max(len(x),8192)))**2; f=np.fft.rfftfreq(max(len(x),8192),1/sr); return f,G
def m(sr,x):
    o=onset(x); a=x[max(0,o-int(0.0005*sr)):o+int(0.005*sr)]; f,G=spec(sr,a)
    cen=(f*G).sum()/G.sum(); r25=10*np.log10(G[(f>=2000)&(f<5000)].sum()/G[(f>=150)&(f<1000)].sum())
    seg=x[o:o+int(0.3*sr)]; f2,G2=spec(sr,seg); ob=np.array([10*np.log10(G2[(f2>=l)&(f2<h)].sum()) for l,h in OCT]); ob-=ob.max()
    return cen,r25,ob
print('attack 5 ms: centroid, 2-5k minus 150-1000 | 0.3 s octaves 125..8k (rel max)')
for s in ('piccolo','5in','6.5in'):
  for sn in ('on','off'):
    rows=[('ref',sr0,cut(R,sr0,REF[(s,sn)],0.45))]
    for d,t in [(p.split(':')[0],p.split(':')[1]) for p in sys.argv[1:]]:
        sr,y=w.read(f'{d}/sd_{s}_{sn}.wav'); rows.append((t,sr,addroom(sr,y.astype(float))[:int(.45*sr)]))
    for t,sr,x in rows:
        c,r,ob=m(sr,x); print(f'{s:7s} {sn:3s} {t:5s} cen {c:5.0f} Hz  2-5k {r:+5.1f} dB | '+' '.join(f'{v:4.0f}' for v in ob))
