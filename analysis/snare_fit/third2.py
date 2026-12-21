import sys,os,numpy as np
from rolllib import load
from why import REF as HREF
from feat import cut
from room2 import addroom2
from strk import REF
fc=200*2**(np.arange(0,19)/3)
def th(sr,x):
    F=np.abs(np.fft.rfft(x*np.hanning(len(x))))**2; f=np.fft.rfftfreq(len(x),1/sr)
    v=np.array([F[(f>=c/2**(1/6))&(f<c*2**(1/6))].sum() for c in fc]); v=10*np.log10(v+1e-30); return v-v.max()
sr,R=load('/home/user/ref/snare.wav')
print('fc     '+' '.join(f'{c:5.0f}' for c in fc))
for s in ('piccolo','5in','6.5in'):
    _,r=load(f'/home/user/ref/roll/{REF[s]}.wav'); o=np.argmax(np.abs(r)>0.1*np.abs(r).max()); rr=th(sr,r[o+int(.1*sr):o+int(.5*sr)])
    h=cut(R,sr,HREF[(s,'on')],0.3); rh=th(sr,h)
    for d in sys.argv[1:]:
        _,m=load(f'{d}/sd_{s}_on_roll.wav'); m=addroom2(sr,m,.35)[int(.1*sr):int(.5*sr)]
        _,mh=load(f'{d}/sd_{s}_on.wav'); mh=addroom2(sr,mh,.35); mh=cut(mh,sr,0.02,0.3)
        print(f'{s:6s} {os.path.basename(d):5s} roll '+' '.join(f'{v:+5.1f}' for v in th(sr,m)-rr))
        print(f'{s:6s} {os.path.basename(d):5s} hit  '+' '.join(f'{v:+5.1f}' for v in th(sr,mh)-rh))
