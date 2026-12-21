import sys; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from scipy.signal import decimate
from why import R,sr0,REF
from feat import cut, load
def esprit(y,K):
  N=len(y); L=N//2
  H=np.array([y[i:i+L] for i in range(N-L+1)])
  U,s,Vh=np.linalg.svd(H,full_matrices=False); U=U[:,:K]
  Phi=np.linalg.lstsq(U[:-1],U[1:],rcond=None)[0]; z=np.linalg.eigvals(Phi)
  V=np.vander(z,N,increasing=True).T; a=np.linalg.lstsq(V,y.astype(complex),rcond=None)[0]
  return z,a
def show(lab,seg,sr,t0=0.002,t1=0.2,K=30):
  q=12; fs=sr/q; d=decimate(seg,q,ftype='fir'); y=d[int(t0*fs):int(t1*fs)]
  z,a=esprit(y,K); f=np.angle(z)*fs/2/np.pi; g=-np.log(np.abs(z))*fs
  sel=(f>150)&(f<700); amp=2*np.abs(a)
  rows=sorted([(f[j],6.91/g[j] if g[j]>0 else 99,20*np.log10(amp[j]+1e-12),np.degrees(np.angle(a[j]))) for j in np.where(sel)[0]])
  mx=max(r[2] for r in rows)
  print(lab+': '+'  '.join(f'{r[0]:.0f}Hz T60 {r[1]:.2f} {r[2]-mx:.0f}dB {r[3]:.0f}°' for r in rows if r[2]-mx>-20))
if __name__=="__main__":
  for s in ("5in","6.5in","piccolo"):
    for sn in ("off","on"):
      show(f"ref {s} {sn}",cut(R,sr0,REF[(s,sn)],0.4),sr0)
      sr,x=load(f"/tmp/full/sd_{s}_{sn}.wav"); show(f"mod {s} {sn}",cut(x,sr,0,0.4),sr)
