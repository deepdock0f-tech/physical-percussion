import sys,os,numpy as np,warnings; warnings.filterwarnings('ignore')
from rolllib import load
from scipy.signal import butter,sosfiltfilt,find_peaks
def iv(x,sr,t0=0.3,t1=1.7):
    y=sosfiltfilt(butter(4,[2000,8000],'bandpass',fs=sr,output='sos'),x)
    e=np.sqrt(np.convolve(y*y,np.ones(int(0.0015*sr))/int(0.0015*sr),'same')); s=e[int(t0*sr):int(t1*sr)]
    d=20*np.log10(s+1e-12); p,_=find_peaks(d,prominence=6,distance=int(0.002*sr))
    g=np.diff(p)/sr*1e3; return len(p)/(t1-t0), np.median(g), np.percentile(g,25), np.percentile(g,75)
for n,f in (('piccolo','piccolo'),('5in','middle'),('6.5in','large')):
    sr,x=load(f'/home/user/ref/roll/{f}.wav'); r=iv(x,sr)
    out=f'ref {n:7s} hits/s {r[0]:5.0f}  gap median {r[1]:4.1f} ms (IQR {r[2]:.1f}-{r[3]:.1f})'
    for d in sys.argv[1:]:
        p=f'{d}/sd_{n}_on_roll.wav'
        if os.path.exists(p):
            sr,y=load(p)
            if os.environ.get('ROOM'):
                from room2 import addroom2; y=addroom2(sr,y,float(os.environ['ROOM']))
            r=iv(y,sr); out+=f' | {os.path.basename(d)} {r[0]:4.0f}/s {r[1]:4.1f} ({r[2]:.1f}-{r[3]:.1f})'
    print(out)
