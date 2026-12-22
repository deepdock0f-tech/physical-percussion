import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from rolllib import load, REF
from roomlib import addroom
from scipy.signal import butter,sosfiltfilt,find_peaks
def env(sr,x,lo,hi,ms):
    y=sosfiltfilt(butter(4,[lo,hi],'bandpass',fs=sr,output='sos'),x); n=max(1,int(ms*1e-3*sr)); return np.sqrt(np.convolve(y**2,np.ones(n)/n,'same'))
def strokes(sr,x,a,b):
    # stroke onsets: rises of the 1-4 kHz envelope (3 ms) above its 40 ms median
    e=env(sr,x,1000,4000,3); d=20*np.log10(e+1e-12)
    p,_=find_peaks(d[a:b],prominence=4,distance=int(0.028*sr)); return p+a
def pattern(sr,x,a,b):
    on=strokes(sr,x,a,b)
    e=env(sr,x,1500,6000,0.5); W=int(0.04*sr); pre=int(0.006*sr)
    segs=[e[o-pre:o-pre+W] for o in on if o-pre>0 and o-pre+W<len(e)]
    m=np.mean([s/s.max() for s in segs],axis=0); m=20*np.log10(m/m.max())
    return len(segs), m[::int(0.001*sr)], np.diff(on)/sr*1e3
for s in os.environ.get('SIZES','piccolo,5in,6.5in').split(','):
    sr,x=load(f'/home/user/ref/roll/{REF[s]}.wav'); o=np.argmax(np.abs(x)>0.05)
    n,m,iv=pattern(sr,x,o,o+int(0.55*sr)); print(f'ref {s:7s} n{n:2d} ivl {np.median(iv):4.0f}:',' '.join(f'{v:3.0f}' for v in m))
    for d in sys.argv[1].split(','):
        sr,x=load(f'{d}/sd_{s}_on_roll.wav'); x=addroom(sr,x)
        n,m,iv=pattern(sr,x,int(0.3*sr),int(1.9*sr)); print(f'{d[-5:]} {s:7s} n{n:2d} ivl {np.median(iv):4.0f}:',' '.join(f'{v:3.0f}' for v in m))
