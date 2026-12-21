import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
from scipy.signal import stft
from why import R,sr0,REF
from feat import load,cut
from envon import env
from roomlib import addroom
O='/mnt/project-files/snare/v5'
sizes=('piccolo','5in','6.5in')
fig,ax=plt.subplots(1,3,figsize=(15,4),sharey=True)
t=np.arange(25)*2+1
for i,s in enumerate(sizes):
  r0=env(sr0,cut(R,sr0,REF[(s,'off')],0.1),2000,8000).max()
  ax[i].plot(t,env(sr0,cut(R,sr0,REF[(s,'on')],0.1),2000,8000)-r0,'k-o',ms=3,label='Reference')
  for d,lab,c in (('/tmp/m15T3','Candidate 1','tab:blue'),('/tmp/c2','Candidate 2','tab:green')):
    sr,x=load(f'{d}/sd_{s}_off.wav'); x=addroom(sr,x); m0=env(sr,cut(x,sr,0,0.1),2000,8000).max()
    sr,x=load(f'{d}/sd_{s}_on.wav'); x=addroom(sr,x); ax[i].plot(t,env(sr,cut(x,sr,0,0.1),2000,8000)-m0,'-o',color=c,ms=3,label=lab)
  ax[i].set_title(f'{s}, snares on: 2-8 kHz level (dB re. snares-off peak)',fontsize=9); ax[i].set_xlabel('ms after the hit'); ax[i].grid(alpha=.3)
ax[0].legend(fontsize=8); plt.tight_layout(); plt.savefig(f'{O}/onset_buzz_envelope_c2.png',dpi=80)
fig,ax=plt.subplots(3,3,figsize=(15,9),sharey=True)
for i,s in enumerate(sizes):
  for c,(lab,d) in enumerate((('Reference',None),('Candidate 1','/tmp/m15T3'),('Candidate 2','/tmp/c2'))):
    if d is None: seg=cut(R,sr0,REF[(s,'on')],0.2)
    else: sr,y=load(f'{d}/sd_{s}_on.wav'); seg=cut(y,sr,0,0.2)
    seg=seg[:int(0.12*sr0)]
    f,tt,Z=stft(seg,sr0,nperseg=256,noverlap=256-32); Zd=20*np.log10(np.abs(Z)+1e-12)
    a=ax[i][c]; a.pcolormesh(tt*1000,f,Zd,vmin=Zd.max()-70,vmax=Zd.max(),shading='auto',cmap='magma'); a.set_yscale('symlog',linthresh=1000); a.set_ylim(100,16000)
    a.set_title(f'{lab}: {s} snares on (first 120 ms)',fontsize=9)
    if c==0: a.set_ylabel('Hz')
for a in ax[-1]: a.set_xlabel('ms')
plt.tight_layout(); plt.savefig(f'{O}/spectrogram_onset_snares_on_c2.png',dpi=72)
