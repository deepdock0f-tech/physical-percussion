import sys,numpy as np, warnings; warnings.filterwarnings('ignore')
from rolllib import load
from room2 import addroom2
from scipy.signal import stft
from scipy.ndimage import median_filter
def m(sr,x,a,b):
    o=np.argmax(np.abs(x)>0.1*np.abs(x).max()); q=x[o+int(a*sr):o+int(b*sr)]
    f,t,Z=stft(q,sr,nperseg=4096,noverlap=3072); P=np.abs(Z)**2; out=[]
    for lo,hi in ((150,600),(600,1500),(1500,4000)):
        k=(f>lo)&(f<hi); S=P[k]+1e-20; out.append(np.mean(np.exp(np.log(S).mean(0))/S.mean(0)))
    G=10*np.log10(P.mean(1)+1e-20); k=(f>150)&(f<1500); res=G[k]-median_filter(G,size=int(150/f[1]))[k]
    out.append(np.sort(res)[-8:].mean())   # mean prominence of the 8 strongest lines
    return out
print('                     flat150-600 600-1500 1500-4000  line prominence (dB)')
for s,rn in (('piccolo','piccolo'),('5in','middle'),('6.5in','large')):
    sr,x=load(f'/home/user/ref/roll/{rn}.wav'); print(f'{s:7s} ref        ',' '.join(f'{v:8.2f}' for v in m(sr,x,.1,.5)))
    for d in sys.argv[1:]:
        _,y=load(f'{d}/sd_{s}_on_roll.wav'); print(f'{s:7s} {d[5:15]:11s}',' '.join(f'{v:8.2f}' for v in m(sr,addroom2(sr,y,.35),.1,.5)))
