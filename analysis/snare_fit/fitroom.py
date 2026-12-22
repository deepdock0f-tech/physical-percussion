import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, scipy.io.wavfile as w, warnings; warnings.filterwarnings('ignore')
from scipy.signal import butter,sosfiltfilt
from room2 import addroom2
OCT=[(125,250),(250,500),(500,1000),(1000,2000),(2000,4000),(4000,8000),(8000,16000)]
TT=np.arange(0.06,0.34,0.03)
def tail(sr,x,last):
    out=[]
    for lo,hi in OCT:
        y=sosfiltfilt(butter(3,[lo,hi],'bandpass',fs=sr,output='sos'),x); m=int(0.01*sr); ee=np.convolve(y**2,np.ones(m)/m,'same'); db=10*np.log10(ee/ee[last:last+int(0.01*sr)].max()+1e-12)
        out.append([db[last+int(t*sr)] for t in TT])
    return np.array(out)
def lastpk(sr,x,a,b):
    n=int(0.002*sr); e=np.convolve(x**2,np.ones(n)/n,'same'); return a+np.argmax(e[a:b])
REF={'piccolo':'piccolo','5in':'middle','6.5in':'large'}
refs={}
for s,r in REF.items():
    sr,X=w.read(f'/home/user/ref/roll/{r}.wav'); x=X.astype(float).mean(1); refs[s]=tail(sr,x,lastpk(sr,x,int(0.5*sr),int(0.62*sr)))
d=sys.argv[1]
for g in map(float,sys.argv[2].split(',')):
  for tl,th in ((1.0,0.6),(0.8,0.5),(1.2,0.7)):
    err=[]
    for s in REF:
        sr,x=w.read(f'{d}/sd_{s}_on_roll.wav'); x=x.astype(float); y=addroom2(sr,x,g,tl,th)
        last=lastpk(sr,y,int(1.9*sr),int(2.02*sr)); err.append(tail(sr,y,last)-refs[s])
    e=np.array(err); print(f'g {g:4.2f} T60 {tl}/{th}: mean diff per band',' '.join(f'{v:+4.1f}' for v in e.mean(axis=(0,2))),f'| |d| {np.abs(e).mean():.1f}')
