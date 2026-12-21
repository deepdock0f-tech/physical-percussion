import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore'); import scipy.io.wavfile as w
from why import R,sr0,REF
from feat import cut
from roomlib import addroom
F0={'piccolo':(262,273),'5in':(236,235),'6.5in':(222,217)}
def v(sr,x,f0):
    x=np.asarray(x,float); o=np.argmax(np.abs(x)>0.1*np.abs(x).max()); seg=x[o+int(0.03*sr):o+int(0.3*sr)]
    G=np.abs(np.fft.rfft(seg*np.hanning(len(seg)),n=1<<16)); f=np.fft.rfftfreq(1<<16,1/sr); G=20*np.log10(np.convolve(G,np.ones(9)/9,'same'))
    k=(f>150)&(f<1000); return G[(f>0.85*f0)&(f<1.15*f0)].max()-G[k].max()
print('snares on, 30-300 ms, with room: f0 region peak minus the highest peak 150-1000 Hz (0 = f0 is the top)')
print('ref       ',' '.join(f'{v(sr0,cut(R,sr0,REF[(s,"on")],0.45),F0[s][0]):+5.1f}' for s in ('piccolo','5in','6.5in')))
for p in sys.argv[1:]:
    out=[]
    for s in ('piccolo','5in','6.5in'):
        f=f'{p}/sd_{s}_on.wav'
        if os.path.exists(f): sr,x=w.read(f); out.append(f'{v(sr,addroom(sr,x.astype(float)),F0[s][1]):+5.1f}')
        else: out.append('   - ')
    print(f'{p[-10:]:10s}',' '.join(out))
