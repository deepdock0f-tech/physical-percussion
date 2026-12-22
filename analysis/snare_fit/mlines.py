# drum-mode lines of a single stroke: narrow peaks standing above the local median (the diffuse part, room or noise)
import sys,os,numpy as np,warnings; warnings.filterwarnings('ignore')
from rolllib import load
from why import REF
from feat import cut
from scipy.ndimage import median_filter
from scipy.signal import find_peaks
B=[(300,450),(450,700),(700,1000),(1000,2000)]
def lines(x,sr,t0=.03,t1=.5):
    s=x[int(t0*sr):int(t1*sr)]; N=1<<18
    S=10*np.log10(np.abs(np.fft.rfft(s*np.hanning(len(s)),N))**2+1e-20); f=np.fft.rfftfreq(N,1/sr)
    m=(f>150)&(f<2000); Sm=S[m]; fm=f[m]; df=fm[1]-fm[0]
    base=median_filter(Sm,int(80/df)); pr=Sm-base
    p,_=find_peaks(Sm,prominence=6,distance=int(6/df))
    p=[i for i in p if pr[i]>6]
    f0=max((i for i in p if 180<fm[i]<320),key=lambda i:Sm[i])
    return fm,Sm,p,f0
def bandmax(x,sr):
    fm,Sm,p,f0=lines(x,sr); out=[]
    for a,b in B:
        q=[Sm[i]-Sm[f0] for i in p if a<=fm[i]<b]; out.append(max(q) if q else -60)
    return fm[f0],out,[(fm[i],Sm[i]-Sm[f0]) for i in p]
if __name__=='__main__':
    sn=os.environ.get('SN','off'); sr,R=load('/home/user/ref/snare.wav')
    print('f0 line, then the strongest line in',B,'(dB to the f0 line)')
    for s in ('piccolo','5in','6.5in'):
        f0,o,_=bandmax(cut(R,sr,REF[(s,sn)],0.6),sr); print(f'{"ref":12s} {s:7s} f0 {f0:4.0f} |',' '.join(f'{v:6.1f}' for v in o))
        for d in sys.argv[1:]:
            p=f'{d}/sd_{s}_{sn}.wav'
            if not os.path.exists(p): continue
            _,y=load(p); f0,o,_=bandmax(cut(y,sr,0.02,0.6),sr); print(f'{os.path.basename(d)[:12]:12s} {s:7s} f0 {f0:4.0f} |',' '.join(f'{v:6.1f}' for v in o))
