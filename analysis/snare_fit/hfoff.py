import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from scipy.signal import butter,sosfilt
from scipy.stats import kurtosis
from feat import load,cut
from why import R,sr0,REF
from roomlib import addroom
from third import third
def m(sr,x):
  o=[]
  # third-octave 0-150ms rel. to 150-800 sum: 5k,8k,10k,12.5k,16k
  fc,t=third(x,sr,0,0.15); ref=10*np.log10(np.sum(10**(t[(fc>=150)&(fc<800)]/10)))
  for f in (4000,6300,8000,10000,12500,16000): o.append(t[np.argmin(abs(fc-f))]-ref)
  # パラパラ: kurtosis of 4-12k signal in 20-150 ms (spiky = high), and of its 1ms envelope
  y=sosfilt(butter(4,[4000,12000],'bandpass',fs=sr,output='sos'),x)[int(.02*sr):int(.15*sr)]
  o.append(kurtosis(y))
  n=int(.0005*sr); e=np.sqrt(np.convolve(y**2,np.ones(n)/n,'same')); o.append(e.std()/e.mean())
  return o
hdr='4k 6.3k 8k 10k 12.5k 16k kurt envCV'
if __name__=='__main__':
  print(' '*16,hdr)
  for s in ('piccolo','5in','6.5in'):
    print(f'ref {s:12s}',' '.join(f'{v:6.1f}' for v in m(sr0,cut(R,sr0,REF[(s,'off')],0.6))))
    for d in sys.argv[1:]:
      sr,x=load(f'{d}/sd_{s}_off.wav'); x=addroom(sr,x)
      print(f'{d[-10:]:16s}',' '.join(f'{v:6.1f}' for v in m(sr,cut(x,sr,0,0.6))))
