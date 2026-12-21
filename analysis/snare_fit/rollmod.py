import sys, numpy as np, scipy.io.wavfile as w
from scipy.signal import butter,sosfiltfilt
for d in sys.argv[1:]:
  for s in ('piccolo','5in','6.5in'):
    sr,x=w.read(f'{d}/sd_{s}_on_roll.wav'); x=x.astype(float); x=x if x.ndim==1 else x[:,0]
    y=sosfiltfilt(butter(4,[1500,8000],'bandpass',fs=sr,output='sos'),x)
    n=int(0.002*sr); e=np.sqrt(np.convolve(y**2,np.ones(n)/n,'same'))
    seg=e[int(0.5*sr):int(2.0*sr)]; db=20*np.log10(seg+1e-12)
    ed=np.convolve(seg,np.ones(n)/n,'same')[::n]; fs=1/0.002
    E=np.abs(np.fft.rfft(ed-ed.mean()))**2; f=np.fft.rfftfreq(len(ed),1/fs)
    b=lambda lo,hi: E[(f>=lo)&(f<hi)].sum()
    print(f'{d:8s} {s:8s} depth p90-p10 {np.percentile(db,90)-np.percentile(db,10):5.1f} dB  share of envelope modulation at 14-18 Hz {b(14,18)/b(5,250):.2f}, 30-48 Hz {b(30,48)/b(5,250):.2f}, 60-120 Hz {b(60,120)/b(5,250):.2f}')
