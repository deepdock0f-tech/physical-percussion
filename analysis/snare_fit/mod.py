import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np
import warnings; warnings.filterwarnings('ignore')
from roomlib import addroom
from scipy.signal import butter,sosfilt
from feat import load,cut
from why import R,sr0,REF
def jag(sr,x):
  y=sosfilt(butter(4,[2000,12000],'bandpass',fs=sr,output='sos'),x); n=int(.01*sr)
  e=10*np.log10(np.convolve(y**2,np.ones(n)/n,'same')+1e-20)
  t=np.arange(int(.06*sr),int(.4*sr),int(.002*sr)); v=e[t]; p=np.polyfit(t,v,2); r=v-np.polyval(p,t)
  return r.std()
def rowd(d,sizes=('piccolo','5in','6.5in')):
  out=[]
  for s in sizes:
    sr,x=load(f'{d}/sd_{s}_on.wav'); x=addroom(sr,x); out.append(jag(sr,cut(x,sr,0,0.6)))
  return out
if __name__=='__main__':
  print('ref',[round(jag(sr0,cut(R,sr0,REF[(s,'on')],0.6)),1) for s in ('piccolo','5in','6.5in')])
  for d in sys.argv[1:]: print(d,np.round(rowd(d),1))
