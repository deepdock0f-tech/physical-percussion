import sys, numpy as np, scipy.io.wavfile as w
from scipy.signal import butter,sosfiltfilt,find_peaks
def load(p):
    sr,x=w.read(p); x=x.astype(float); x=x.mean(1) if x.ndim>1 else x; return sr,x/32768
for p in sys.argv[1:]:
    sr,x=load(p)
    for lo,hi in ((80,400),(1500,8000)):
        y=sosfiltfilt(butter(4,[lo,hi],'bandpass',fs=sr,output='sos'),x)
        n=int(0.006*sr); e=np.sqrt(np.convolve(y**2,np.hanning(n)/np.hanning(n).sum(),'same'))
        db=20*np.log10(e/e.max()+1e-9); on=np.argmax(db>-30)
        pk,_=find_peaks(db,prominence=2,distance=int(0.025*sr))
        pk=pk[(pk>=on)&(pk<on+int(0.6*sr))]
        t=(pk-on)/sr*1000
        print(p.split('/')[-1][:12],lo,hi,'stroke-ish peaks', ' '.join(f'{a:.0f}:{b:.0f}' for a,b in zip(t,db[pk])),' | mean int',round(np.mean(np.diff(t)),1))
