# single strokes vs the reference: 1/3-octave shape (0-300 ms) RMS error, and m=1 (315-380 Hz) minus fundamental at 20-150 ms
import os,sys,numpy as np,warnings; warnings.filterwarnings('ignore')
from rolllib import load
from why import R,sr0,REF
from feat import cut
from room2 import addroom2
fc=160*2**(np.arange(0,20)/3)
F0={'piccolo':(240,285),'5in':(215,255),'6.5in':(195,240)}
def th(sr,x):
    F=np.abs(np.fft.rfft(x*np.hanning(len(x))))**2; f=np.fft.rfftfreq(len(x),1/sr)
    v=np.array([F[(f>=c/2**(1/6))&(f<c*2**(1/6))].sum() for c in fc]); v=10*np.log10(v+1e-30); return v-10*np.log10(np.sum(10**(v/10)))
def m1(sr,x,s):
    q=x[int(.02*sr):int(.15*sr)]; S=np.abs(np.fft.rfft(q*np.hanning(len(q)),1<<15))**2; f=np.fft.rfftfreq(1<<15,1/sr)
    L=lambda a,b:10*np.log10(S[(f>=a)&(f<b)].sum()); return L(315,380)-L(*F0[s])
def one(d):
    out=[]
    for sn in ('off','on'):
        for s in ('piccolo','5in','6.5in'):
            r=cut(R,sr0,REF[(s,sn)],0.3); sr,x=load(f'{d}/sd_{s}_{sn}.wav'); x=cut(addroom2(sr,x,.35),sr,0.02,0.3)
            dd=th(sr,x)-th(sr0,r); out.append((sn,s,np.sqrt(np.mean(dd**2)),m1(sr,x,s)-m1(sr0,r,s),dd))
    return out
if __name__=='__main__':
    for d in sys.argv[1:]:
        o=one(d); print(f'{os.path.basename(d):10s} shapeRMS '+' '.join(f'{v[2]:4.1f}' for v in o)+f' mean {np.mean([v[2] for v in o]):4.2f} | m1-f0 vs ref '+' '.join(f'{v[3]:+5.1f}' for v in o))
