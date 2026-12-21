import sys,os,numpy as np, warnings; warnings.filterwarnings('ignore')
from rolllib import load
from room2 import addroom2
from why import R,sr0,REF
from feat import cut
fc=200*2**(np.arange(0,22)/12)
def semi(sr,q):
    S=np.abs(np.fft.rfft(q*np.hanning(len(q)),1<<17))**2; f=np.fft.rfftfreq(1<<17,1/sr)
    v=np.array([S[(f>=c*2**(-1/24))&(f<c*2**(1/24))].sum() for c in fc]); v=10*np.log10(v); return v-v.max()
SZ={'piccolo':'piccolo','5in':'middle','6.5in':'large'}
def err(a,b): d=np.maximum(a,-20)-np.maximum(b,-20); return np.sqrt(np.mean(d**2))
for s in os.environ.get('SIZES','piccolo,5in,6.5in').split(','):
    _,x=load(f'/home/user/ref/roll/{SZ[s]}.wav'); o=np.argmax(np.abs(x)>0.1*np.abs(x).max()); rr=semi(48000,x[o+4800:o+24000])
    rh=semi(sr0,cut(R,sr0,REF[(s,'on')],0.4)[960:int(.3*sr0)])
    out=[]
    for d in sys.argv[1:]:
        o=[]
        if os.path.exists(f'{d}/sd_{s}_on_roll.wav'):
            _,y=load(f'{d}/sd_{s}_on_roll.wav'); y=addroom2(48000,y,.35); o.append(f'roll {err(semi(48000,y[4800:4800*19]),rr):4.1f}')
        if os.path.exists(f'{d}/sd_{s}_on.wav'):
            _,y=load(f'{d}/sd_{s}_on.wav'); y=cut(addroom2(48000,y,.35),48000,0.02,0.4); o.append(f'hit {err(semi(48000,y[960:int(.3*48000)]),rh):4.1f}')
        out.append(f'{os.path.basename(d.rstrip("/"))}: '+' '.join(o))
    print(s,' | '.join(out))
