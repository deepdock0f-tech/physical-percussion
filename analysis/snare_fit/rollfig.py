import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, scipy.io.wavfile as w
from roomlib import addroom
import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
from scipy.signal import stft
def load(p):
    sr,x=w.read(p); x=x.astype(float); x=x.mean(1) if x.ndim>1 else x; return sr,x/np.abs(x).max()
def sp(a,x,sr,t):
    f,tt,Z=stft(x,sr,nperseg=1024,noverlap=960); D=20*np.log10(np.abs(Z)+1e-12); D-=D.max()
    a.pcolormesh(tt,f,D,vmin=-70,vmax=0,cmap='magma',shading='auto'); a.set_ylim(0,10000); a.set_title(t)
d=sys.argv[1]; out=sys.argv[2]
fig,ax=plt.subplots(3,2,figsize=(14,9))
for i,(s,r) in enumerate((('piccolo','piccolo'),('5in','middle'),('6.5in','large'))):
    sr,x=load(f'/home/user/ref/roll/{r}.wav'); on=np.argmax(np.abs(x)>0.05)
    sp(ax[i,0],x[on:on+int(0.6*sr)],sr,f'reference roll ({r})')
    sr,x=load(f'{d}/sd_{s}_on_roll.wav'); x=addroom(sr,x)
    sp(ax[i,1],x[int(0.5*sr):int(1.1*sr)],sr,f'model ({s}, with room)')
plt.tight_layout(); plt.savefig(out,dpi=int(os.environ.get('DPI','70')))
