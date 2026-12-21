import numpy as np
from why import get
for sn in ('off','on'):
 for size in ('5in','piccolo'):
  for src in ('ref','A'):
    sr,x=get(src,size,sn); n=int(.001*sr)
    e=np.sqrt(np.convolve(x**2,np.ones(n)/n,'same')); 
    v=[20*np.log10(e[int(ms/1000*sr)]/e.max()+1e-9) for ms in range(0,61,3)]
    print(size,sn,src,f'peak@{1000*np.argmax(e)/sr:.1f}ms crest={20*np.log10(np.abs(x).max()/np.sqrt((x[:int(.3*sr)]**2).mean())):.1f}dB',' '.join(f'{a:.0f}' for a in v))
