import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from feat import load,cut
from why import R,sr0,REF
from roomlib import addroom
from scipy.signal import butter,sosfiltfilt
B=[(150,300),(300,600),(600,1200),(1200,2400),(2400,4800),(4800,9600),(9600,16000)]
def rates(sr,x):
  out=[]
  for lo,hi in B:
    y=sosfiltfilt(butter(4,[lo,hi],'bandpass',fs=sr,output='sos'),x)
    n=int(0.01*sr); e=10*np.log10(np.array([np.mean(y[i:i+n]**2) for i in range(0,int(0.4*sr),n)])+1e-30)
    t=np.arange(len(e))*0.01; s1=(t>=0.06)&(t<0.15); s2=(t>=0.15)&(t<0.3)
    out.append((np.polyfit(t[s1],e[s1],1)[0],np.polyfit(t[s2],e[s2],1)[0]))
  return out
sn=sys.argv[1]
print('bands',' '.join(f'{lo}-{hi}' for lo,hi in B),' (dB/s at 60-150 / 150-300 ms)')
for s in ('piccolo','5in','6.5in'):
  r=rates(sr0,cut(R,sr0,REF[(s,sn)],0.6)); print(f'ref {s:8s}',' '.join(f'{a:5.0f}/{b:4.0f}' for a,b in r))
  for d in sys.argv[2:]:
    sr,x=load(f'{d}/sd_{s}_{sn}.wav'); m=rates(sr,cut(addroom(sr,x),sr,0,0.6)); print(f'{d[-8:]:12s}',' '.join(f'{a:5.0f}/{b:4.0f}' for a,b in m))
    m=rates(sr,cut(x,sr,0,0.6)); print(f'{"dry":12s}',' '.join(f'{a:5.0f}/{b:4.0f}' for a,b in m))
