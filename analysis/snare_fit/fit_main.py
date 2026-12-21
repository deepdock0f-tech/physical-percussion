import sys, numpy as np
sys.path.insert(0,'/home/user/scratch'); sys.path.insert(0,'/home/user/physical-percussion/analysis')
from fit_t import *
from scipy.signal import find_peaks
def pk(f,X,n=10):
  Xd=20*np.log10(X+1e-12); p,_=find_peaks(Xd,prominence=4); p=p[np.argsort(-Xd[p])][:n]
  return f[p], Xd[p]-Xd[p].max()
def cost(fr,ar,fm,am):
  c=0
  for F,A in zip(fr,ar): c+=10**(A/20)*np.min(np.abs(1200*np.log2(fm/F)))
  for F,A in zip(fm,am): c+=10**(A/20)*np.min(np.abs(1200*np.log2(fr/F)))
  return c
import sd_modes as S
R2=2*S.SIGMA_C/S.SIGMA_B   # tritone between the heads' own frequencies (the makers' tuning)
for name,L,t,fmain,top in (('piccolo',0.0889,0.04,262,523.25),('5in',0.127,1.13,236,466.16),('6.5in',0.165,2.285,222,440.0)):
  lo,hi=2000,15000
  for it in range(14):
    Tb=np.sqrt(lo*hi); f0=min(d['f'] for d in S.solve_m(S.A,0,L,Tb,Tb*R2,ntrack=1))
    if f0<fmain: lo=Tb
    else: hi=Tb
  f11=np.sqrt(Tb/S.SIGMA_B)*3.8317/S.A/2/np.pi
  f,R=ref_spec(t); msk=(f>140)&(f<1000); fr,ar=pk(f[msk],R[msk])
  md=mode_list(Tb,Tb*R2,L,mmax=6,nt=4); M=model_spec(md,L,f[msk]); fm,am=pk(f[msk],M)
  print(name,f'Tb {Tb:.0f} Tc {Tb*R2:.0f}  vacuo f11_b {f11:.0f} (tuning {top})  cost {cost(fr,ar,fm,am):.0f}')
  print('  ref  ',[(round(a),round(b)) for a,b in zip(fr,ar)])
  print('  model',[(round(a),round(b)) for a,b in zip(fm,am)])
