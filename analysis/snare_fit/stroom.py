import numpy as np
from scipy.signal import fftconvolve
def irs(sr,g,d=0.3,t60=1.0,pre=0.005):
    n=int(1.5*sr); t=np.arange(n)/sr; env=np.exp(-6.91*t/t60)*(t>pre)
    r1=np.random.default_rng(1).standard_normal(n); r2=np.random.default_rng(2).standard_normal(n)
    F1=np.fft.rfft(r1); F2=np.fft.rfft(r2); f=np.fft.rfftfreq(n,1/sr)
    c=np.sinc(2*f*d/343.0)  # diffuse-field coherence of two omnis d apart
    FR=c*F1+np.sqrt(np.clip(1-c*c,0,1))*F2
    hL=r1*env; hR=np.fft.irfft(FR,n)*env
    out=[]
    for h in (hL,hR):
        h=h*g/np.sqrt((h**2).sum()); h[0]=1.0; out.append(h)
    return out
def stereo_room(sr,x,g,d=0.3):
    hL,hR=irs(sr,g,d); return np.stack([fftconvolve(x,hL)[:len(x)],fftconvolve(x,hR)[:len(x)]],1)
