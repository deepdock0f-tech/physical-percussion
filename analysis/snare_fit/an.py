import scipy.io.wavfile as w,numpy as np,sys
from scipy.signal import find_peaks
sr,x=w.read(sys.argv[1]); x=x.astype(float); x=x.mean(1) if x.ndim>1 else x; x/=32768
ons=[0.04,1.13,2.285,3.35,4.345,5.35]
for k,t in enumerate(ons):
  i0=int((t-0.03)*sr); seg=x[i0:i0+int(0.9*sr)]
  a=np.argmax(np.abs(seg)>0.05*np.abs(seg).max()); seg=seg[a:]
  pk=np.abs(seg).max()
  # env decay
  def rms(s,e): return 20*np.log10(np.sqrt(np.mean(seg[int(s*sr):int(e*sr)]**2))+1e-12)
  r=[rms(a_,a_+0.01) for a_ in (0,0.05,0.1,0.2,0.3,0.5)]
  # spectrum 0-60ms, and 100-400 ms
  def spec(s,e,n=1<<16):
    q=seg[int(s*sr):int(e*sr)]*np.hanning(int((e-s)*sr)); X=np.abs(np.fft.rfft(q,n)); f=np.fft.rfftfreq(n,1/sr); return f,X
  f,X=spec(0.0,0.3)
  m=(f>80)&(f<2000); Xd=20*np.log10(X+1e-9)
  p,_=find_peaks(Xd*m,prominence=6,distance=20)
  p=p[np.argsort(-Xd[p])][:8]
  f2,X2=spec(0,0.05)
  cen=(f2*X2**2).sum()/(X2**2).sum()
  bands=[(50,200),(200,500),(500,1000),(1000,2000),(2000,5000),(5000,10000),(10000,20000)]
  be=[10*np.log10((X2[(f2>=lo)&(f2<hi)]**2).sum()+1e-12) for lo,hi in bands]
  bm=max(be)
  # stereo info
  print(f'#{k} t={t} pk={20*np.log10(pk):.1f} env(dB) ',[round(v-r[0],1) for v in r],' cent50ms=',round(cen))
  print('   peaks', sorted([(round(f[i],1),round(Xd[i]-Xd[p].max(),1)) for i in p]))
  print('   bands50ms', [round(b-bm,1) for b in be])
