import sys; sys.path.insert(0,'/home/user/scratch')
from score import *
import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
from scipy.signal import stft
d=sys.argv[1]; out=sys.argv[2]; title=sys.argv[3] if len(sys.argv)>3 else ''
order=[('piccolo','off'),('5in','off'),('6.5in','off'),('piccolo','on'),('5in','on'),('6.5in','on')]
fig,ax=plt.subplots(6,2,figsize=(12,16),sharey=True)
for r,k in enumerate(order):
  segs=[cut(X0,sr0,REF[k],0.6)]
  s2,y=load(f'{d}/sd_{k[0]}_{k[1]}.wav'); segs.append(cut(y,s2,0.02,0.6))
  for c,seg in enumerate(segs):
    seg=seg[:int(0.6*sr0)]; seg=seg/np.sqrt(np.mean(seg[:int(0.15*sr0)]**2))
    f,t,Z=stft(seg,sr0,nperseg=1024,noverlap=1024-128)
    Zd=20*np.log10(np.abs(Z)+1e-9)
    a=ax[r][c]; a.pcolormesh(t,f,Zd,vmin=Zd.max()-80,vmax=Zd.max(),shading='auto',cmap='magma'); a.set_yscale('symlog',linthresh=1000); a.set_ylim(100,20000)
    a.set_title(f"{'Reference' if c==0 else 'Model'}: {k[0]} snares {k[1]}",fontsize=10)
    if c==0: a.set_ylabel('Hz')
for a in ax[-1]: a.set_xlabel('s')
fig.suptitle(title); plt.tight_layout(); plt.savefig(out,dpi=70)
