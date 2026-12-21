import scipy.io.wavfile as w,numpy as np,sys
from scipy.signal import find_peaks, butter, sosfilt
def load(fn):
  sr,x=w.read(fn); x=x.astype(float); x=x.mean(1) if x.ndim>1 else x
  return sr, x/ (32768 if np.abs(x).max()>2 else 1)
def cut(x,sr,t,dur=1.0):
  seg=x[max(0,int((t-0.02)*sr)):int((t+dur)*sr)]
  i=np.argmax(np.abs(seg)>0.1*np.abs(seg).max()); i=max(0,i-int(0.002*sr)); return seg[i:]
BANDS=[(100,200),(200,400),(400,800),(800,1600),(1600,3200),(3200,6400),(6400,12800),(12800,20000)]
def feats(seg,sr):
  F={}
  env=np.sqrt(np.convolve(seg**2,np.ones(int(.002*sr))/int(.002*sr),'same'))
  pk=env.max(); ip=np.argmax(env)
  F['rise_ms']=1000*(ip-np.argmax(env>0.1*pk))/sr
  edb=20*np.log10(env/pk+1e-12)
  for d in (20,40):
    j=np.where(edb[ip:]>-d)[0]; F[f't{d}_ms']=1000*j[-1]/sr if len(j) else 0
  n=1<<16
  def spec(a,b):
    q=seg[int(a*sr):int(b*sr)]; q=q*np.hanning(len(q)); X=np.abs(np.fft.rfft(q,n))**2; return np.fft.rfftfreq(n,1/sr),X
  for a,b in ((0,.02),(.02,.06),(.06,.15),(.15,.3)):
    f,X=spec(a,b); F[f'cent_{int(a*1000)}-{int(b*1000)}']=(f*X).sum()/X.sum()
  f,X=spec(0,.05); be=np.array([X[(f>=lo)&(f<hi)].sum() for lo,hi in BANDS]); F['bands']=10*np.log10(be/be.max()+1e-12)
  # band decay: T for -20 dB on 5ms-rms of band-filtered signal
  bt=[]
  for lo,hi in BANDS:
    sos=butter(4,[lo,min(hi,sr/2-100)],'bandpass',fs=sr,output='sos'); y=sosfilt(sos,seg)
    e=np.sqrt(np.convolve(y**2,np.ones(int(.005*sr))/int(.005*sr),'same')); m=np.argmax(e)
    j=np.where(20*np.log10(e[m:]/e[m]+1e-12)>-20)[0]; bt.append(1000*j[-1]/sr)
  F['band_t20_ms']=np.array(bt)
  f,X=spec(0,.3); Xd=10*np.log10(X+1e-20); msk=(f>100)&(f<2000)
  p,_=find_peaks(np.where(msk,Xd,-400),prominence=6,distance=15); p=p[np.argsort(-Xd[p])][:8]
  F['peaks']=sorted((round(f[i]),round(Xd[i]-Xd[p].max(),1)) for i in p)
  return F
def show(name,F):
  print(name, ' '.join(f"{k}={v:.0f}" for k,v in F.items() if np.isscalar(v)))
  print('   bands0-50ms', np.round(F['bands'],1), ' bandT20ms', np.round(F['band_t20_ms']))
  print('   peaks', F['peaks'])
if __name__=='__main__':
  sr,x=load(sys.argv[1]); ts=[float(v) for v in sys.argv[2].split(',')]
  for k,t in enumerate(ts): show(f'#{k}',feats(cut(x,sr,t),sr))
