import numpy as np,sys
from scipy.signal import butter,sosfilt,stft
from feat import load,cut
D='/mnt/project-files/snare/v1/'
REF={('piccolo','off'):0.04,('5in','off'):1.13,('6.5in','off'):2.285,('piccolo','on'):3.35,('5in','on'):4.345,('6.5in','on'):5.35}
sr0,R=load('/home/user/ref/snare.wav')
def get(src,size,sn):
  if src=='ref': return sr0,cut(R,sr0,REF[(size,sn)],0.6)
  if src=='v2': sr,x=load(f'/tmp/cur2/sd_{size}_{sn}.wav'); return sr,cut(x,sr,0.0,0.6)
  sr,x=load(f'{D}{src}_{size}_snares_{sn}.wav'); return sr,cut(x,sr,0.0,0.6)
def metrics(sr,x):
  out={}
  f,t,Z=stft(x,sr,nperseg=2048,noverlap=1536); P=np.abs(Z)**2
  # tonality: spectral flatness in 150-1500 Hz, frames 100-300 ms (1=noise, 0=pure tones)
  m=(f>150)&(f<1500); k=(t>.1)&(t<.3)
  S=P[m][:,k]+1e-20; out['flat_lo']=np.mean(np.exp(np.log(S).mean(0))/S.mean(0))
  m=(f>2000)&(f<10000); S=P[m][:,k]+1e-20; out['flat_hi']=np.mean(np.exp(np.log(S).mean(0))/S.mean(0))
  # envelope of 2-12k band: level at 100,200,300ms rel. to peak
  sos=butter(4,[2000,12000],'bandpass',fs=sr,output='sos'); y=sosfilt(sos,x)
  n=int(.005*sr); e=np.sqrt(np.convolve(y**2,np.ones(n)/n,'same')); ed=20*np.log10(e/e.max()+1e-9)
  for ms in (50,100,200,300): out[f'hi@{ms}']=ed[int(ms/1000*sr)]
  # periodicity of hi-band envelope (rattle): autocorr peak in 3-20 ms lag, envelope 20-200ms
  n=int(.001*sr); e=np.sqrt(np.convolve(y**2,np.ones(n)/n,'same'))[int(.02*sr):int(.2*sr)]
  e=e-e.mean(); a=np.correlate(e,e,'full')[len(e)-1:]; a/=a[0]
  L=slice(int(.003*sr),int(.02*sr)); j=np.argmax(a[L])+L.start
  out['rattle_r']=a[j]; out['rattle_ms']=1000*j/sr
  # strongest narrow line 1.5-5k in 200-500ms (prominence over median)
  m=(f>1500)&(f<5000); k=(t>.2)&(t<.5); s=P[m][:,k].mean(1)
  out['line_dB']=10*np.log10(s.max()/np.median(s)); out['line_Hz']=f[m][np.argmax(s)]
  # overall level decay of whole signal
  n=int(.01*sr); e=np.sqrt(np.convolve(x**2,np.ones(n)/n,'same')); ed=20*np.log10(e/e.max()+1e-9)
  for ms in (100,200,300): out[f'all@{ms}']=ed[int(ms/1000*sr)]
  # attack: 10-90% rise of 1ms env
  n=int(.0005*sr); e=np.sqrt(np.convolve(x**2,np.ones(n)/n,'same'))[:int(.03*sr)]
  out['rise_ms']=1000*(np.argmax(e>.9*e.max())-np.argmax(e>.1*e.max()))/sr
  return out
if __name__=='__main__':
  keys=None
  for sn in ('off','on'):
    for size in ('piccolo','5in','6.5in'):
      for src in ('ref','A','B'):
        if sn=='off' and src=='B': continue
        try: o=metrics(*get(src,size,sn))
        except Exception as ex: print(src,size,sn,ex); continue
        if keys is None: keys=list(o); print('size sn src',' '.join(keys))
        print(size,sn,src,' '.join(f'{o[k]:.2f}' if abs(o[k])<10 else f'{o[k]:.0f}' for k in keys))
