import sys,os,numpy as np, scipy.io.wavfile as w
from room2 import addroom2
import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
from scipy.signal import stft
from rolllib import load
O='/mnt/project-files/snare/roll9'
V={'now':'/tmp/cand','new':'/tmp/L5/fs0.25'}
X={}
for s in ('piccolo','5in','6.5in'):
    for k,d in V.items():
        sr,x=load(f'{d}/sd_{s}_on_roll.wav'); y=addroom2(sr,x,0.35); X[(s,k)]=y
    # same RMS over the roll (0.1-1.9 s) for both, peak of the louder at -3 dBFS
    r={k:np.sqrt(np.mean(X[(s,k)][int(.1*sr):int(1.9*sr)]**2)) for k in V}
    g={k:1/r[k] for k in V}; pk=max(np.abs(X[(s,k)]*g[k]).max() for k in V)
    for k in V: w.write(f'{O}/roll9_{s}_{k}_with_room.wav',sr,(X[(s,k)]*g[k]/pk*0.708*32767).astype(np.int16))
def sp(a,x,sr,t):
    f,tt,Z=stft(x/np.abs(x).max(),sr,nperseg=1024,noverlap=960); D=20*np.log10(np.abs(Z)+1e-12); D-=D.max()
    a.pcolormesh(tt,f,D,vmin=-70,vmax=0,cmap='magma',shading='auto'); a.set_yscale('symlog',linthresh=500); a.set_ylim(100,12000); a.set_title(t,fontsize=10)
fig,ax=plt.subplots(3,3,figsize=(15,9),sharey=True)
for i,(s,r) in enumerate((('piccolo','piccolo'),('5in','middle'),('6.5in','large'))):
    sr,x=load(f'/home/user/ref/roll/{r}.wav'); on=np.argmax(np.abs(x)>0.05*np.abs(x).max())
    sp(ax[i,0],x[max(0,on-int(.005*sr)):on+int(0.6*sr)],sr,f'reference roll ({s})')
    sp(ax[i,1],X[(s,'now')][:int(0.6*sr)],sr,f'now (light model + room), {s}')
    sp(ax[i,2],X[(s,'new')][:int(0.6*sr)],sr,f'candidate (light model + room), {s}')
for a in ax[:,0]: a.set_ylabel('Hz')
for a in ax[-1]: a.set_xlabel('s')
plt.tight_layout(); plt.savefig(f'{O}/spectrogram_roll9.png',dpi=80)
