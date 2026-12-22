import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore'); import scipy.io.wavfile as w
from why import R,sr0,REF
from feat import cut
F0={'piccolo':(262,273),'5in':(236,235),'6.5in':(222,217)}
F1={'piccolo':(352,372),'5in':(346,343),'6.5in':(338,338)}
def e(sr,x,lo,hi,t1=0.4):
    seg=x[:int(t1*sr)]; G=np.abs(np.fft.rfft(seg*np.hanning(len(seg))))**2; f=np.fft.rfftfreq(len(seg),1/sr); return 10*np.log10(G[(f>=lo)&(f<hi)].sum())
def ratio(sr,x,s,i):
    f0=F0[s][i]; f1=F1[s][i]; return e(sr,x,0.85*f0,1.2*f0)-e(sr,x,0.95*f1,1.08*f1)
sz=os.environ.get('SIZES','piccolo,5in,6.5in').split(',')
print('fundamental minus m=1 (dB), snares on | off')
print('ref        ',' | '.join(f"{s} {ratio(sr0,cut(R,sr0,REF[(s,'on')],0.45),s,0):+5.1f} {ratio(sr0,cut(R,sr0,REF[(s,'off')],0.45),s,0):+5.1f}" for s in sz))
for d in sys.argv[1:]:
    out=[]
    for s in sz:
        v=[]
        for sn in ('on','off'):
            p=f'{d}/sd_{s}_{sn}.wav'
            if os.path.exists(p): sr,y=w.read(p); v.append(ratio(sr,y.astype(float),s,1))
            else: v.append(np.nan)
        out.append(f'{s} {v[0]:+5.1f} {v[1]:+5.1f}')
    print(f'{d[-10:]:11s}',' | '.join(out))
