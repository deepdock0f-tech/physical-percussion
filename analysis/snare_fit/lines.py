import sys,os,numpy as np, warnings; warnings.filterwarnings('ignore')
from rolllib import load
from room2 import addroom2
from scipy.ndimage import median_filter
from scipy.signal import find_peaks
def lines(sr,x,lo=300,hi=1200,a=.1,b=.5):
    o=np.argmax(np.abs(x)>0.1*np.abs(x).max()); q=x[o+int(a*sr):o+int(b*sr)]
    S=10*np.log10(np.abs(np.fft.rfft(q*np.hanning(len(q))))**2+1e-30); f=np.fft.rfftfreq(len(q),1/sr)
    r=S-median_filter(S,size=int(80/f[1])); k=(f>lo)&(f<hi); p,_=find_peaks(r[k],distance=int(15/f[1]))
    v=np.sort(r[k][p])[-6:]; return v.mean()
SZ={'piccolo':'piccolo','5in':'middle','6.5in':'large'}
sizes=os.environ.get('SIZES','piccolo,5in,6.5in').split(',')
for s in sizes:
    sr,x=load(f'/home/user/ref/roll/{SZ[s]}.wav'); o=[f'ref {lines(sr,x):4.1f}']
    for d in sys.argv[1:]:
        p=f'{d}/sd_{s}_on_roll.wav'
        if os.path.exists(p): _,y=load(p); o.append(f'{os.path.basename(d.rstrip("/"))} {lines(sr,addroom2(sr,y,.35)):4.1f}')
    print(s,' | '.join(o))
