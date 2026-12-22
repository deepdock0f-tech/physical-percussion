import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings, itertools; warnings.filterwarnings('ignore')
from scipy.signal import fftconvolve,butter,sosfiltfilt
from feat import load,cut
from why import R,sr0,REF
def ir2(sr,g,tr,t60=1.0,seed=1,n_s=1.2):
  rng=np.random.default_rng(seed); n=int(n_s*sr); t=np.arange(n)/sr
  h=rng.standard_normal(n)*(1-np.exp(-t/tr))*np.exp(-6.91*t/t60); h*=np.sqrt(g)/np.sqrt((h**2).sum()); h[0]=1.0; return h
B=((150,400),(2000,8000))
def envs(sr,x):
  o=[]
  for lo,hi in B:
    y=sosfiltfilt(butter(4,[lo,hi],'bandpass',fs=sr,output='sos'),x); n=int(0.004*sr)
    o.append(10*np.log10(np.array([np.mean(y[i*n:(i+1)*n]**2) for i in range(40)])+1e-30))
  return np.array(o)
D=sys.argv[1] if len(sys.argv)>1 else '/tmp/full'
refs={}; mods={}
for s in ('piccolo','5in','6.5in'):
  for sn in ('off','on'):
    refs[(s,sn)]=envs(sr0,cut(R,sr0,REF[(s,sn)],0.3))
    sr,x=load(f'{D}/sd_{s}_{sn}.wav'); mods[(s,sn)]=cut(x,sr,0,0.3)
def score(g,tr,sn='off',verbose=False):
  h=ir2(sr0,g,tr); err=[]
  for s in ('piccolo','5in','6.5in'):
    r=refs[(s,sn)]; m=envs(sr0,fftconvolve(mods[(s,sn)],h)[:len(mods[(s,sn)])])
    # normalize each by the snares-off lo-band max of the same source
    r=r-refs[(s,'off')][0].max() if sn=='on' else r-r[0].max()
    m=m-m[0].max() if sn=='off' else m
    err.append(np.sqrt(np.mean((m-r)**2)))
  return np.mean(err)
if __name__=='__main__':
  best=[]
  for g in (0,1,3,10,30,100):
    for tr in (0.002,0.005,0.01,0.02,0.04):
      e=score(g,tr); best.append((e,g,tr)); print(f'g {g:5} tr {tr:.3f} err {e:.2f}',flush=True)
  print(sorted(best)[:5])
