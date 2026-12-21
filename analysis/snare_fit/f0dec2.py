import sys,os,numpy as np,warnings; warnings.filterwarnings('ignore')
from rolllib import load
from why import REF
from feat import cut
from scipy.signal import butter,sosfiltfilt
sr,R=load('/home/user/ref/snare.wav')
F0={'piccolo':(262,273),'5in':(236,235),'6.5in':(222,217)}
T=(0.02,0.05,0.1,0.2,0.3)
def env(x,f):
    y=sosfiltfilt(butter(2,[f*0.95,f*1.05],'bandpass',fs=sr,output='sos'),x)
    e=np.sqrt(np.convolve(y*y,np.ones(240)/240,'same')); d=20*np.log10(e+1e-12); d-=d.max()
    return np.array([d[int(t*sr)] for t in T])
print('snares on: f0 band (dB to max) at',T)
for s in ('piccolo','5in','6.5in'):
    r=env(cut(R,sr,REF[(s,'on')],0.6),F0[s][0]); print(f'ref       {s:7s}',' '.join(f'{v:6.1f}' for v in r))
    for d in sys.argv[1:]:
        p=f'{d}/sd_{s}_on.wav'
        if os.path.exists(p): _,y=load(p); print(f'{os.path.basename(d)[:9]:9s} {s:7s}',' '.join(f'{v:6.1f}' for v in env(cut(y,sr,.02,.6),F0[s][1])))
