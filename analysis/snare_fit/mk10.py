import numpy as np, scipy.io.wavfile as w
from room2 import addroom2
from rolllib import load
import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
from scipy.signal import stft
O='/mnt/project-files/snare/roll10'; V={'now':'/tmp/A5','new':'/tmp/B5'}
for kind,a,b in (('roll','on_roll',None),('single','on',None)):
    X={k:addroom2(48000,load(f'{d}/sd_5in_{a}.wav')[1],.35) for k,d in V.items()}
    pk=max(np.abs(x).max() for x in X.values())   # same gain for both: the level difference is real
    for k,x in X.items(): w.write(f'{O}/{kind}10_5in_{k}_with_room.wav',48000,(x/pk*0.708*32767).astype(np.int16))
def sp(a,x,sr,t):
    f,tt,Z=stft(x/np.abs(x).max(),sr,nperseg=1024,noverlap=960); D=20*np.log10(np.abs(Z)+1e-12); D-=D.max()
    a.pcolormesh(tt,f,D,vmin=-70,vmax=0,cmap='magma',shading='auto'); a.set_yscale('symlog',linthresh=500); a.set_ylim(100,12000); a.set_title(t,fontsize=10)
fig,ax=plt.subplots(1,3,figsize=(15,3.6),sharey=True)
sr,x=load('/home/user/ref/roll/middle.wav'); on=np.argmax(np.abs(x)>0.05*np.abs(x).max()); sp(ax[0],x[on:on+int(.6*sr)],sr,'reference roll (5in)')
for i,k in enumerate(V): sr,y=load(f'{O}/roll10_5in_{k}_with_room.wav'); sp(ax[i+1],y[:int(.6*sr)],sr,f'{k} (light model + room), 5in')
ax[0].set_ylabel('Hz'); [a.set_xlabel('s') for a in ax]
plt.tight_layout(); plt.savefig(f'{O}/spectrogram_roll10_5in.png',dpi=80)
