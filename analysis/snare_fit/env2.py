import numpy as np
from why import get
from scipy.signal import butter,sosfilt
for sn in ('off','on'):
 for size in ('piccolo','5in','6.5in'):
  for src in ('ref','A'):
    sr,x=get(src,size,sn)
    for lab,b in (('all',None),('<400',(60,400)),('>2k',(2000,12000))):
      y=x if b is None else sosfilt(butter(4,b,'bandpass',fs=sr,output='sos'),x)
      n=int(.005*sr); e=np.sqrt(np.convolve(y**2,np.ones(n)/n,'same'))
      v=[20*np.log10(e[int(ms/1000*sr)]/e.max()+1e-9) for ms in (2,10,20,30,40,60,80,100,150,200,300,400)]
      print(f'{size:7s} {sn:3s} {src:3s} {lab:5s} pk@{1000*np.argmax(e)/sr:5.1f}',' '.join(f'{a:4.0f}' for a in v))
