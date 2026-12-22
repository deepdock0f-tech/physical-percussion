import numpy as np, scipy.io.wavfile as w
from room2 import addroom2
from rolllib import load
import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
from scipy.signal import stft
from why import R,sr0,REF
from feat import cut
O='/mnt/project-files/snare/free1'; V={'now':'/tmp/G_base','new':'/tmp/G_ff15'}; sr=48000
X={}
for s in ('piccolo','5in','6.5in'):
    Y={}
    for k,d in V.items():
        h=addroom2(sr,load(f'{d}/sd_{s}_on.wav')[1],.35)[:int(1.0*sr)]; r=addroom2(sr,load(f'{d}/sd_{s}_on_roll.wav')[1],.35)
        Y[k]=np.r_[h,r]; X[(s,k)]=(h,r)
    pk=max(np.abs(y).max() for y in Y.values())
    for k,y in Y.items(): w.write(f'{O}/free1_{s}_{k}_single_then_roll_with_room.wav',sr,(y/pk*0.708*32767).astype(np.int16))
def sp(a,x,t,dur):
    x=x[:int(dur*sr)]; f,tt,Z=stft(x/np.abs(x).max(),sr,nperseg=1024,noverlap=960); D=20*np.log10(np.abs(Z)+1e-12); D-=D.max()
    a.pcolormesh(tt,f,D,vmin=-70,vmax=0,cmap='magma',shading='auto'); a.set_yscale('symlog',linthresh=500); a.set_ylim(100,12000); a.set_title(t,fontsize=9)
fig,ax=plt.subplots(6,3,figsize=(15,17),sharey=True)
for i,(s,rn) in enumerate((('piccolo','piccolo'),('5in','middle'),('6.5in','large'))):
    sp(ax[2*i,0],cut(R,sr0,REF[(s,'on')],0.5),f'reference single ({s}, snares on)',.5)
    _,x=load(f'/home/user/ref/roll/{rn}.wav'); on=np.argmax(np.abs(x)>0.05*np.abs(x).max()); sp(ax[2*i+1,0],x[on:],f'reference roll ({s})',.6)
    for j,k in enumerate(V):
        h,r=X[(s,k)]; sp(ax[2*i,j+1],cut(h,sr,0.02,0.5),f'{k}: single ({s}, light model + room)',.5); sp(ax[2*i+1,j+1],r,f'{k}: roll ({s})',.6)
plt.tight_layout(); plt.savefig(f'{O}/spectrogram_free1.png',dpi=65)
