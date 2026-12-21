# (roll − single) spectrum, model vs reference: what the roll mechanics change, apart from the shared timbre
import sys,os,numpy as np
from rolllib import load
from why import REF as HREF
from feat import cut
from room2 import addroom2
from strk import REF
fc=200*2**(np.arange(0,19)/3)
def th(sr,x):
    F=np.abs(np.fft.rfft(x*np.hanning(len(x))))**2; f=np.fft.rfftfreq(len(x),1/sr)
    v=np.array([F[(f>=c/2**(1/6))&(f<c*2**(1/6))].sum() for c in fc]); v=10*np.log10(v+1e-30); return v-10*np.log10(np.sum(10**(v/10)))
sr,R=load('/home/user/ref/snare.wav')
def rs(sr,roll,hit):
    o=np.argmax(np.abs(roll)>0.1*np.abs(roll).max()); return th(sr,roll[o+int(.1*sr):o+int(.5*sr)])-th(sr,hit[:int(.4*sr)])
print('fc          '+' '.join(f'{c:5.0f}' for c in fc))
for s in ('piccolo','5in','6.5in'):
    _,r=load(f'/home/user/ref/roll/{REF[s]}.wav'); h=cut(R,sr,HREF[(s,'on')],0.45); ref=rs(sr,r,h)
    print(f'{s:6s} ref  '+' '.join(f'{v:+5.1f}' for v in ref))
    for d in sys.argv[1:]:
        hp=f'{d}/sd_{s}_on.wav'
        if not os.path.exists(hp): hp=f"{os.environ.get('HIT','/tmp/cand')}/sd_{s}_on.wav"
        _,m=load(f'{d}/sd_{s}_on_roll.wav'); m=addroom2(sr,m,.35); _,mh=load(hp); mh=cut(addroom2(sr,mh,.35),sr,0.02,0.45)
        print(f'{s:6s} {os.path.basename(d)[:5]:5s}d'+' '.join(f'{v:+5.1f}' for v in rs(sr,m,mh)-ref))
