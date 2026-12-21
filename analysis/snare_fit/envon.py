import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from why import R,sr0,REF
from feat import load,cut
from scipy.signal import butter,sosfiltfilt
from roomlib import addroom
def env(sr,x,lo,hi,n_ms=2,N=25):
  y=sosfiltfilt(butter(4,[lo,hi],'bandpass',fs=sr,output='sos'),x); n=int(n_ms/1000*sr)
  return 10*np.log10(np.array([np.mean(y[i*n:(i+1)*n]**2) for i in range(N)])+1e-30)
if __name__=='__main__':
  s=sys.argv[1]
  r={sn:env(sr0,cut(R,sr0,REF[(s,sn)],0.1),2000,8000) for sn in ('off','on')}; R0=r['off'].max()
  print(f'{"ref on":14s}',' '.join(f'{v-R0:4.0f}' for v in r['on']))
  for d in sys.argv[2:]:
    sr,x=load(f'{d}/sd_{s}_off.wav'); x=addroom(sr,x); M0=env(sr,cut(x,sr,0,0.1),2000,8000).max()
    sr,x=load(f'{d}/sd_{s}_on.wav'); x=addroom(sr,x); m=env(sr,cut(x,sr,0,0.1),2000,8000)
    print(f'{d[-12:]:14s}',' '.join(f'{v-M0:4.0f}' for v in m))
