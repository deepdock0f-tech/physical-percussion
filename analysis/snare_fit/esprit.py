import scipy.io.wavfile as w,numpy as np,sys
from scipy.signal import decimate
sr,x=w.read(sys.argv[1]); x=x.astype(float); x=x.mean(1) if x.ndim>1 else x; x/=32768
ons=[float(v) for v in sys.argv[2].split(',')]
t0,t1=float(sys.argv[3]),float(sys.argv[4]); K=int(sys.argv[5]) if len(sys.argv)>5 else 40
q=8; fs=sr/q
def esprit(y,K):
  N=len(y); L=N//2
  H=np.array([y[i:i+L] for i in range(N-L+1)])
  U,s,Vh=np.linalg.svd(H,full_matrices=False); U=U[:,:K]
  Phi=np.linalg.lstsq(U[:-1],U[1:],rcond=None)[0]; z=np.linalg.eigvals(Phi)
  V=np.vander(z,N,increasing=True).T; a=np.linalg.lstsq(V,y.astype(complex),rcond=None)[0]
  return z,a
for k,t in enumerate(ons):
  seg=x[int(t*sr)-int(0.02*sr):int(t*sr)+int(1.2*sr)]
  i=np.argmax(np.abs(seg)>0.1*np.abs(seg).max()); seg=seg[i:]
  d=decimate(seg,q,ftype='fir'); y=d[int(t0*fs):int(t1*fs)]
  z,a=esprit(y,K)
  f=np.angle(z)*fs/2/np.pi; g=-np.log(np.abs(z))*fs
  sel=(f>60)&(f<2400)
  amp=2*np.abs(a)*np.exp(-g*0)   # at t0
  rows=sorted([(f[j],6.91/g[j] if g[j]>0 else 99,20*np.log10(amp[j]+1e-12)) for j in np.where(sel)[0]])
  mx=max(r[2] for r in rows)
  print(f'#{k}: ' + '  '.join(f'{r[0]:.0f}Hz/T60 {r[1]:.2f}/{r[2]-mx:.0f}dB' for r in rows if r[2]-mx>-35))
