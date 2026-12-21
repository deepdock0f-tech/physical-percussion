import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore'); import scipy.io.wavfile as w
from why import R,sr0,REF
from feat import cut
F0={'piccolo':(262,273),'5in':(236,235),'6.5in':(222,217)}
F1={'piccolo':(352,372),'5in':(346,343),'6.5in':(338,338)}
def pk(sr,x,f):
    seg=x[int(0.03*sr):int(0.3*sr)]; G=np.abs(np.fft.rfft(seg*np.hanning(len(seg)),n=1<<16)); fr=np.fft.rfftfreq(1<<16,1/sr)
    return 20*np.log10(G[(fr>f*0.97)&(fr<f*1.03)].max())
def d(sr,x,s,i): x=np.asarray(x,float); o=np.argmax(np.abs(x)>0.1*np.abs(x).max()); x=x[o:]; return pk(sr,x,F0[s][i])-pk(sr,x,F1[s][i])
print('body 30-300 ms: peak(f0) - peak(m=1) dB, piccolo/5in/6.5in, off | on')
for sn in ('off','on'):
    print('ref       ',sn,' '.join(f'{d(sr0,cut(R,sr0,REF[(s,sn)],0.45),s,0):+5.1f}' for s in ('piccolo','5in','6.5in')))
for p in sys.argv[1:]:
    out=[]
    for sn in ('off','on'):
        out.append(' '.join(f'{d(*w.read(f"{p}/sd_{s}_{sn}.wav"),s,1):+5.1f}' for s in ('piccolo','5in','6.5in')))
    print(f'{p[-10:]:10s}',' | '.join(out))
