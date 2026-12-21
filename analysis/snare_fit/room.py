import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from scipy.signal import fftconvolve,butter,sosfilt
from feat import load,cut
from why import R,sr0,REF
def ir(sr,g,t60=1.0,pre=0.005,seed=1):
  rng=np.random.default_rng(seed); n=int(1.5*sr); t=np.arange(n)/sr
  h=rng.standard_normal(n)*np.exp(-6.91*t/t60)*(t>pre); h*= g/np.sqrt((h**2).sum())
  h[0]=1.0; return h
def env(sr,x,b,ms):
  y=x if b is None else sosfilt(butter(4,b,'bandpass',fs=sr,output='sos'),x)
  n=int(.005*sr); e=np.sqrt(np.convolve(y**2,np.ones(n)/n,'same')); return [20*np.log10(e[int(m/1000*sr)]/e.max()+1e-9) for m in ms]
MS=(10,30,60,100,200,300,400)
def report(d,size,sn,g):
  rx=cut(R,sr0,REF[(size,sn)],0.6); sr,x=load(f'{d}/sd_{size}_{sn}.wav'); x=cut(x,sr,0,0.6)
  y=fftconvolve(x,ir(sr,g))[:len(x)]
  out=[]
  for b in (None,(60,400),(2000,12000)):
    a=env(sr0,rx,b,MS); m=env(sr,y,b,MS); out.append(np.mean(np.abs(np.array(a)-np.array(m))))
  return out
if __name__=='__main__':
  d=sys.argv[1]
  for g in (0,0.5,1,2,4,8):
    r=[report(d,s,sn,g) for s in ('piccolo','5in','6.5in') for sn in ('off','on')]
    print(g,np.round(np.mean(r,0),1), np.round(np.mean(r),1))
