# score a roll render against the reference: stroke profiles (dB, -3..35 ms) per band + octave spectrum + centroid
import sys,os,numpy as np
from strk import prof,REF,load,addroom2
from rolllib import feats
PB=[(500,1000),(1000,2500),(2500,6000),(6000,12000)]
def P(sr,x):
    pk,o=prof(sr,x); t=np.arange(-5,40,1000/sr); k=(t>=-3)&(t<=35)
    return {b:o[b][k] for b in PB}
_ref={}
def ref(s):
    if s not in _ref:
        sr,x=load(f'/home/user/ref/roll/{REF[s]}.wav'); _ref[s]=(P(sr,x),feats(sr,x))
    return _ref[s]
def score(path,s):
    sr,x=load(path); x=addroom2(sr,x,0.35); pr,fr=ref(s); pm,fm=P(sr,x),feats(sr,x)
    # profile: smooth 3 ms to reduce noise, compare spike (t=0..2) and body (5..35) separately
    t=np.linspace(-3,35,len(pm[PB[0]]))
    out={}
    for b in PB:
        def sb(v): 
            l=lambda a,c: 10*np.log10(np.mean(10**(v[(t>=a)&(t<c)]/10)))
            return l(0,2.5)-l(5,35), l(-3,-0.5)-l(5,35)
        (sm,pm_),(sr_,pr_)=sb(pm[b]),sb(pr[b]); out[f'spk{b[0]}']=sm-sr_; out[f'pre{b[0]}']=pm_-pr_
    db=fm['bands']-fr['bands']; out['bands']=db; out['cent']=fm['cent']/fr['cent']; out['jump']=fm['jump']-fr['jump']
    F0={'piccolo':(240,285),'5in':(215,255),'6.5in':(200,240)}[s]
    def m1(z):
        o=np.argmax(np.abs(z)>0.1*np.abs(z).max()); q=z[o+int(.1*sr):o+int(.5*sr)]
        S=np.abs(np.fft.rfft(q*np.hanning(len(q))))**2; f=np.fft.rfftfreq(len(q),1/sr)
        L=lambda a,b: 10*np.log10(S[(f>=a)&(f<b)].sum()); return L(325,380)-L(*F0)
    _,xr=load(f'/home/user/ref/roll/{REF[s]}.wav'); out['m1']=m1(x)-m1(xr)
    out['E']=np.sqrt(np.mean([out[f'spk{b[0]}']**2 for b in PB[1:]]+list(db[1:]**2)+[out['m1']**2/2,out['jump']**2/2]))
    return out
if __name__=='__main__':
  for d in sys.argv[1:]:
    for s in ('piccolo','5in','6.5in'):
        p=f'{d}/sd_{s}_on_roll.wav'
        if not os.path.exists(p): continue
        o=score(p,s)
        print(f'{os.path.basename(d):10s} {s:7s} E {o["E"]:4.1f} spike(model-ref dB) '+' '.join(f'{o[f"spk{b[0]}"]:+5.1f}' for b in PB)+'  pre '+' '.join(f'{o[f"pre{b[0]}"]:+5.1f}' for b in PB)+f'  oct '+' '.join(f'{v:+4.0f}' for v in o['bands'])+f'  m1 {o["m1"]:+5.1f}  cent x{o["cent"]:.2f} jump {o["jump"]:+.1f}')
