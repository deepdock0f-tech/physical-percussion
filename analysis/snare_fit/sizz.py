import sys,os,numpy as np,warnings; warnings.filterwarnings('ignore')
from rolllib import load
from why import REF
from feat import cut
from scipy.signal import butter,sosfiltfilt
sr,R=load('/home/user/ref/snare.wav')
T=(0.005,0.02,0.05,0.1,0.2)
def prof(x):
    lo=sosfiltfilt(butter(2,[150,350],'bandpass',fs=sr,output='sos'),x)
    hi=sosfiltfilt(butter(2,[2000,8000],'bandpass',fs=sr,output='sos'),x)
    e=lambda y: 10*np.log10(np.convolve(y*y,np.ones(480)/480,'same')+1e-20)
    L,H=e(lo),e(hi); ref=L.max()
    return [H[int(t*sr)]-ref for t in T]
print('2-8 kHz (10 ms rms) relative to the 150-350 Hz peak, at',T)
for s in ('piccolo','5in','6.5in'):
    print(f'ref     {s:7s}',' '.join(f'{v:6.1f}' for v in prof(cut(R,sr,REF[(s,"on")],0.6))))
    for d in sys.argv[1:]:
        if not os.path.exists(f'{d}/sd_{s}_on.wav'): continue
        _,y=load(f'{d}/sd_{s}_on.wav'); print(f'{os.path.basename(d)[:7]:7s} {s:7s}',' '.join(f'{v:6.1f}' for v in prof(cut(y,sr,.02,.6))))
