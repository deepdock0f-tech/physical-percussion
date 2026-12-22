import sys,os,numpy as np,warnings; warnings.filterwarnings('ignore')
from rolllib import load
from why import REF
from feat import cut
from room2 import addroom2
sr,R=load('/home/user/ref/snare.wav')
F0={'piccolo':260,'5in':236,'6.5in':218}
B=[(300,450),(450,700),(700,1000),(1000,2000)]
def bl(x,sr,f0,t0=.03,t1=.5):
    s=x[int(t0*sr):int(t1*sr)]; S=np.abs(np.fft.rfft(s*np.hanning(len(s))))**2; f=np.fft.rfftfreq(len(s),1/sr)
    e=lambda a,b: S[(f>=a)&(f<b)].sum()
    r=e(0.9*f0,1.12*f0); return [10*np.log10(e(a,b)/r) for a,b in B]
sn=os.environ.get('SN','off')
print('bands vs f0 band:',B)
for s in ('piccolo','5in','6.5in'):
    print(f'{"ref":10s} {s:7s}',' '.join(f'{v:6.1f}' for v in bl(cut(R,sr,REF[(s,sn)],0.6),sr,F0[s])))
    for d in sys.argv[1:]:
        p=f'{d}/sd_{s}_{sn}.wav'
        if not os.path.exists(p): continue
        _,y=load(p); y=(addroom2(sr,y,.35) if os.environ.get("ROOM")=="1" else y); y=cut(y,sr,0.02,0.6); f0m={'piccolo':273,'5in':235,'6.5in':217}[s]
        print(f'{os.path.basename(d)[:10]:10s} {s:7s}',' '.join(f'{v:6.1f}' for v in bl(y,sr,f0m)))
