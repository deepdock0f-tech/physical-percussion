import sys,os,numpy as np,warnings; warnings.filterwarnings('ignore')
from rolllib import load
from why import REF
from feat import cut
from room2 import addroom2
from scipy.signal import find_peaks
sr,R=load('/home/user/ref/snare.wav')
def pk(x,sr,t0,t1,label,n=14):
    s=x[int(t0*sr):int(t1*sr)]; s=s*np.hanning(len(s)); N=1<<18
    S=20*np.log10(np.abs(np.fft.rfft(s,N))+1e-12); f=np.fft.rfftfreq(N,1/sr)
    m=(f>150)&(f<1400); Sm=S[m]-S[m].max(); fm=f[m]
    p,_=find_peaks(Sm,distance=int(8/(sr/N)),prominence=3)
    p=p[np.argsort(Sm[p])[-n:]]; p=np.sort(p)
    print(f'{label:18s}',' '.join(f'{fm[i]:.0f}({Sm[i]:+.0f})' for i in p))
dirs=sys.argv[1:]
sn=os.environ.get('SN','off'); t0=float(os.environ.get('T0','0.01')); t1=float(os.environ.get('T1','0.3'))
for s in ('piccolo','5in','6.5in'):
    pk(cut(R,sr,REF[(s,sn)],0.6),sr,t0,t1,f'ref {s}')
    for d in dirs:
        _,y=load(f'{d}/sd_{s}_{sn}.wav'); y=(addroom2(sr,y,.35) if os.environ.get("ROOM","1")=="1" else y); pk(cut(y,sr,0.02,0.6),sr,t0,t1,f'{os.path.basename(d)} {s}')
