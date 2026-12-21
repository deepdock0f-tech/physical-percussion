import numpy as np
from why import get
from scipy.signal import butter,sosfilt
for sn in ('off','on'):
 for size in ('piccolo','5in','6.5in'):
    sr,x=get('ref',size,sn)
    y=sosfilt(butter(4,4000,'highpass',fs=sr,output='sos'),x)
    n=int(.0005*sr); e=np.sqrt(np.convolve(y**2,np.ones(n)/n,'same'))
    v=[20*np.log10(e[int(ms/1000*sr)]/e.max()+1e-9) for ms in np.arange(0,70,2)]
    print(f'{size:7s} {sn}',' '.join(f'{a:3.0f}' for a in v))
    a=np.abs(x[:int(.07*sr)]); print('   peak|x| per 5ms',' '.join(f'{20*np.log10(a[i:i+int(.005*sr)].max()/a.max()):3.0f}' for i in range(0,int(.07*sr),int(.005*sr))))
