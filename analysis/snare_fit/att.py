import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings, os; warnings.filterwarnings('ignore')
from scipy.signal import butter,sosfilt
from feat import load,cut
from why import R,sr0,REF
from roomlib import addroom
def m(sr,x,sn):
  o=[]
  for a,b in ((0,.005),(.005,.01),(.01,.02),(.02,.04)):
    q=x[int(a*sr):int(b*sr)]; q=q*np.hanning(len(q)); X=np.abs(np.fft.rfft(q,8192))**2; f=np.fft.rfftfreq(8192,1/sr)
    o.append((f*X).sum()/X.sum())
  # low(<400) and high(>2k) level in 0-5,5-10,10-20 ms relative to the low band's max over 0-100ms
  lo=sosfilt(butter(4,[60,400],'bandpass',fs=sr,output='sos'),x); hi=sosfilt(butter(4,[2000,16000],'bandpass',fs=sr,output='sos'),x)
  def lv(y,a,b): return 10*np.log10((y[int(a*sr):int(b*sr)]**2).mean()+1e-20)
  L=lv(lo,0,.1)
  for y in (lo,hi):
    for a,b in ((0,.005),(.005,.01),(.01,.02),(.02,.04)): o.append(lv(y,a,b)-L)
  return o
hdr='cent0-5 5-10 10-20 20-40 | lo0-5 5-10 10-20 20-40 | hi0-5 5-10 10-20 20-40 (dB rel. low 0-100ms)'
if __name__=='__main__':
  sn=sys.argv[1]; print(' '*14,hdr)
  for s in ('piccolo','5in','6.5in'):
    print(f'ref {s:10s}',' '.join(f'{v:6.0f}' for v in m(sr0,cut(R,sr0,REF[(s,sn)],0.6),sn)))
    for d in sys.argv[2:]:
      sr,x=load(f'{d}/sd_{s}_{sn}.wav'); x=addroom(sr,x)
      print(f'{d[-10:]:14s}',' '.join(f'{v:6.0f}' for v in m(sr,cut(x,sr,0,0.6),sn)))
