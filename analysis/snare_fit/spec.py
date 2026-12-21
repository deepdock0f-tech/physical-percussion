import scipy.io.wavfile as w,numpy as np,sys
import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
from scipy.signal import stft
sr,x=w.read('ref/snare.wav'); x=x.astype(float).mean(1)/32768
ons=[0.04,1.13,2.285,3.35,4.345,5.35]
fig,ax=plt.subplots(2,3,figsize=(18,9))
for k,t in enumerate(ons):
  seg=x[int((t-0.02)*sr):int((t+0.9)*sr)]
  f,tt,Z=stft(seg,sr,nperseg=1024,noverlap=1024-128)
  a=ax[k//3][k%3]; a.pcolormesh(tt,f,20*np.log10(np.abs(Z)+1e-9),vmin=-120,vmax=-40,shading='auto'); a.set_yscale('symlog',linthresh=500); a.set_ylim(80,20000); a.set_title(f'#{k}')
plt.tight_layout(); plt.savefig('scratch/ref_spec.png',dpi=60)
# waveform
fig,ax=plt.subplots(6,1,figsize=(14,12))
for k,t in enumerate(ons):
  seg=x[int((t-0.02)*sr):int((t+0.9)*sr)]; ax[k].plot(np.arange(len(seg))/sr,seg,lw=.4)
plt.tight_layout(); plt.savefig('scratch/ref_wave.png',dpi=50)
