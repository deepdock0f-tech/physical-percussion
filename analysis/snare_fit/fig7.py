import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
from scipy.signal import stft
from why import R,sr0,REF
from feat import load,cut
O='/mnt/project-files/snare/v6'
for sn in ('off','on'):
  fig,ax=plt.subplots(3,3,figsize=(15,9),sharey=True)
  for i,s in enumerate(('piccolo','5in','6.5in')):
    for c,(lab,d) in enumerate((('Reference',None),('Full model','/tmp/f4'),('Plugin (light)','/tmp/L4'))):
      if d is None: seg=cut(R,sr0,REF[(s,sn)],0.6)
      else: sr,y=load(f'{d}/sd_{s}_{sn}.wav'); seg=cut(y,sr,0,0.6)
      seg=seg[:int(0.4*sr0)]
      f,tt,Z=stft(seg,sr0,nperseg=512,noverlap=512-64); Zd=20*np.log10(np.abs(Z)+1e-12)
      a=ax[i][c]; a.pcolormesh(tt*1000,f,Zd,vmin=Zd.max()-75,vmax=Zd.max(),shading='auto',cmap='magma'); a.set_yscale('symlog',linthresh=1000); a.set_ylim(100,16000)
      a.set_title(f'{lab}: {s}, snares {sn}',fontsize=9)
      if c==0: a.set_ylabel('Hz')
  for a in ax[-1]: a.set_xlabel('ms')
  plt.tight_layout(); plt.savefig(f'{O}/spectrogram_snares_{sn}.png',dpi=72)
