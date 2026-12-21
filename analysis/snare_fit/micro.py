import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from rolllib import load, REF
from roomlib import addroom
from scipy.signal import butter,sosfiltfilt,find_peaks
from scipy.ndimage import median_filter
def m(sr,x,onset=None):
    y=sosfiltfilt(butter(4,[2000,10000],'bandpass',fs=sr,output='sos'),x)
    n=int(0.0005*sr); e=np.sqrt(np.convolve(y**2,np.ones(n)/n,'same'))
    if onset is None: onset=np.argmax(e>0.05*e.max())
    a,b=onset+int(0.05*sr),onset+int(0.5*sr)
    E=e[a:b]; db=20*np.log10(E+1e-12)
    # graininess: 0.5 ms envelope over its 8 ms running median, p90
    med=median_filter(db,size=int(0.008*sr)); g=np.percentile(db-med,90)
    # periodicity: normalized autocorrelation of the dB envelope (detrended by 20 ms median) at 2-20 ms lags
    d=db-median_filter(db,size=int(0.02*sr)); d-=d.mean(); ac=np.correlate(d,d,'full')[len(d)-1:]; ac/=ac[0]
    lags=np.arange(int(0.002*sr),int(0.02*sr)); k=lags[np.argmax(ac[lags])]
    # micro events
    p,_=find_peaks(db,prominence=3,distance=int(0.0015*sr)); iv=np.diff(p)/sr*1e3; lv=db[p]
    # attack: rise over 1 ms before each peak
    rise=np.array([db[i]-db[max(0,i-int(0.001*sr))] for i in p])
    # transient centroid: 2 ms windows at events vs between
    return dict(g=g,acmax=ac[k],aclag=k/sr*1e3,ivm=np.median(iv),ivcv=np.std(iv)/np.mean(iv),lvsd=np.std(lv),rise=np.median(rise),rate=len(p)/0.45)
def cent(sr,x,onset):
    seg=x[onset+int(0.05*sr):onset+int(0.5*sr)]; F=np.abs(np.fft.rfft(seg))**2; f=np.fft.rfftfreq(len(seg),1/sr); return (F*f).sum()/F.sum()
def row(name,o): print(f"{name:16s} grain {o['g']:4.1f} dB  periodicity {o['acmax']:.2f} @ {o['aclag']:4.1f} ms  events {o['rate']:4.0f}/s  interval {o['ivm']:4.1f} ms cv {o['ivcv']:.2f}  level sd {o['lvsd']:3.1f} dB  rise/1ms {o['rise']:4.1f} dB")
for s in ('piccolo','5in','6.5in'):
    sr,x=load(f'/home/user/ref/roll/{REF[s]}.wav'); row(f'ref {s}',m(sr,x))
    for d in sys.argv[1].split(','):
        sr,x=load(f'{d}/sd_{s}_on_roll.wav'); x=addroom(sr,x); row(f'{d[-6:]} {s}',m(sr,x,int(0.5*sr)-int(0.05*sr)))
