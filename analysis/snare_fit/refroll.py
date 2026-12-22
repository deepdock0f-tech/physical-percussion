import sys, numpy as np, scipy.io.wavfile as w
from scipy.signal import butter,sosfiltfilt,find_peaks
def load(p):
    sr,x=w.read(p); x=x.astype(float); x=x.mean(1) if x.ndim>1 else x; return sr,x/32768
def analyze(name,sr,x,t0=None,t1=None):
    y=sosfiltfilt(butter(4,[1500,8000],'bandpass',fs=sr,output='sos'),x)
    n=int(0.001*sr); e=np.sqrt(np.convolve(y**2,np.ones(n)/n,'same'))
    db=20*np.log10(e/e.max()+1e-9)
    on=np.argmax(db>-30)
    p,_=find_peaks(db,prominence=4,distance=int(0.003*sr))
    p=p[p>=on]
    t=(p-on)/sr*1000
    print(name,'onset',round(on/sr,3),'s; peaks (ms, dB):')
    print('  ',' '.join(f'{a:.0f}:{b:.0f}' for a,b in zip(t,db[p]) if a<700))
    d=np.diff(t); print('   intervals ms', ' '.join(f'{v:.0f}' for v in d[:60]))
    seg=e[on+int(0.05*sr):on+int(0.5*sr)]; sdb=20*np.log10(seg+1e-12)
    ed=np.convolve(seg,np.ones(n)/n,'same')[::n]
    E=np.abs(np.fft.rfft(ed-ed.mean()))**2; f=np.fft.rfftfreq(len(ed),0.001)
    k=(f>5)&(f<250); top=f[k][np.argsort(E[k])[-5:]]
    print('   depth p90-p10',round(np.percentile(sdb,90)-np.percentile(sdb,10),1),'dB; top env mod freqs', np.round(top,1))
for n in sys.argv[1:]:
    sr,x=load(n); analyze(n.split('/')[-1],sr,x)
