import sys; sys.path.insert(0,'/home/user/scratch')
from score import *
import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
from scipy.signal import stft
cols=[('Reference',None),('Model A (default)','/tmp/CA'),('Model B (wire_hi_gamma 20)','/tmp/CB')]
order=[('piccolo','off'),('5in','off'),('6.5in','off'),('piccolo','on'),('5in','on'),('6.5in','on')]
out=sys.argv[1]; which=sys.argv[2].split(',')
rows=[k for k in order if k[1] in which]
fig,ax=plt.subplots(len(rows),3,figsize=(15,3*len(rows)),sharey=True,squeeze=False)
for r,k in enumerate(rows):
  for c,(lab,d) in enumerate(cols):
    if d is None: seg=cut(X0,sr0,REF[k],0.6)
    else: s2,y=load(f'{d}/sd_{k[0]}_{k[1]}.wav'); seg=cut(y,s2,0.02,0.6)
    seg=seg[:int(0.5*sr0)]
    f,t,Z=stft(seg,sr0,nperseg=1024,noverlap=1024-128); Zd=20*np.log10(np.abs(Z)+1e-12)
    a=ax[r][c]; a.pcolormesh(t,f,Zd,vmin=Zd.max()-75,vmax=Zd.max(),shading='auto',cmap='magma'); a.set_yscale('symlog',linthresh=1000); a.set_ylim(100,20000)
    a.set_title(f"{lab}: {k[0]} snares {k[1]}",fontsize=9)
    if c==0: a.set_ylabel('Hz')
for a in ax[-1]: a.set_xlabel('s')
plt.tight_layout(); plt.savefig(out,dpi=72)
