import numpy as np, matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
plt_font=1
import matplotlib as _m; _m.rcParams['font.family']='IPAGothic'
from why import get
from scipy.signal import butter,sosfilt
fig,ax=plt.subplots(2,3,figsize=(13,6.5),sharex=True,sharey=True)
for r,sn in enumerate(('off','on')):
  for c,(lab,b) in enumerate((('全体',None),('低域 60–400 Hz',(60,400)),('高域 2–12 kHz',(2000,12000)))):
    a=ax[r,c]
    for src,col in (('ref','k'),('v2','tab:blue'),('v2r','tab:green')):
      sr,x=get('v2' if src=='v2r' else src,'5in',sn)
      if src=='v2r':
        from roomlib import addroom; import os; os.environ['ROOM']='0.5'; x=addroom(sr,x)
      y=x if b is None else sosfilt(butter(4,b,'bandpass',fs=sr,output='sos'),x)
      n=int(.005*sr); e=np.sqrt(np.convolve(y**2,np.ones(n)/n,'same')); t=np.arange(len(e))/sr*1000
      a.plot(t,20*np.log10(e/e.max()+1e-9),col,lw=1.2,label={'ref':'参照','v2':'2版目（乾いた音）','v2r':'2版目＋解析用の響き（T60 1 s）'}[src])
    a.set_title(f'5" スネア{"なし" if sn=="off" else "あり"}：{lab}',fontsize=10); a.set_ylim(-60,2); a.set_xlim(0,500); a.grid(alpha=.3)
    if c==0: a.set_ylabel('dB（各自の最大を0）')
    if r==1: a.set_xlabel('ms')
ax[0,0].legend()
plt.rcParams['font.family']='sans-serif'
fig.tight_layout(); fig.savefig('/mnt/project-files/snare/v2/envelope_5in.png',dpi=110)
