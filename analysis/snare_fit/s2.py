import sys; sys.path.insert(0,'/home/user/scratch')
from roomlib import addroom
import sys,numpy as np
sys.path.insert(0,'/home/user/scratch')
import warnings; warnings.filterwarnings('ignore')
from feat import load,cut,feats
from why import metrics,REF,R,sr0
from scipy.signal import butter,sosfilt
def lv(sr,x,b,ms):
  y=x if b is None else sosfilt(butter(4,b,'bandpass',fs=sr,output='sos'),x)
  n=int(.005*sr); e=np.sqrt(np.convolve(y**2,np.ones(n)/n,'same')); return [20*np.log10(e[int(m/1000*sr)]/e.max()+1e-9) for m in ms]
def row(sr,x):
  o=metrics(sr,x); F=feats(x,sr)
  lo=lv(sr,x,(60,400),(100,200)); hi=lv(sr,x,(2000,12000),(100,200,300)); al=lv(sr,x,None,(100,200,300))
  main=max(F['peaks'],key=lambda p:p[1])[0] if F['peaks'] else 0
  return [main,F['band_t20_ms'][1]]+lo+hi+al+[o['flat_hi'],o['line_dB'],o['line_Hz']]+list(F['bands'][4:7])
hdr='main lo_t20 lo@100 lo@200 hi@100 hi@200 hi@300 all@100 all@200 all@300 flat_hi line_dB line_Hz b1.6k b3.2k b6.4k'
def show(lab,v): print(f'{lab:14s}',' '.join(f'{a:6.2f}' if abs(a)<1 else f'{a:6.0f}' for a in v))
if __name__=='__main__':
  d=sys.argv[1]; sizes=sys.argv[2].split(',') if len(sys.argv)>2 else ['piccolo','5in','6.5in']; sn=sys.argv[3] if len(sys.argv)>3 else 'on'
  print(' '*14,hdr)
  for s in sizes:
    show(f'ref {s}',row(sr0,cut(R,sr0,REF[(s,sn)],0.6)))
    sr,x=load(f'{d}/sd_{s}_{sn}.wav'); x=addroom(sr,x); show(f'mod {s}',row(sr,cut(x,sr,0.0,0.6)))
