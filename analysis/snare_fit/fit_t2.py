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
if __name__!='__main__': raise SystemExit
L=float(sys.argv[1]); t=float(sys.argv[2])
f,R=ref_spec(t); msk=(f>140)&(f<1000); fr,ar=pk(f[msk],R[msk])
print('ref',np.round(fr),np.round(ar))
res=[]
for Tb in np.geomspace(float(sys.argv[3]),float(sys.argv[4]),int(sys.argv[5])):
  for ratio in np.geomspace(0.4,3.0,int(sys.argv[6])):
    md=mode_list(Tb,Tb*ratio,L,mmax=6,nt=4); M=model_spec(md,L,f[msk]); fm,am=pk(f[msk],M)
    c=cost(fr,ar,fm,am); res.append((c,Tb,Tb*ratio)); print(f'{Tb:.0f} {Tb*ratio:.0f} {c:.0f}  ',np.round(fm[:6]),flush=True)
res.sort(); print('BEST',res[:5])
