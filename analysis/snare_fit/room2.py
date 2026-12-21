import numpy as np
from scipy.signal import butter,sosfilt,fftconvolve
OCT=[(20,250),(250,500),(500,1000),(1000,2000),(2000,4000),(4000,8000),(8000,23000)]
def t60(fc,t_lo=1.0,t_hi=0.6):
    # T60 from t_lo at <=500 Hz to t_hi at 8 kHz, log-linear in frequency
    x=np.clip((np.log2(fc)-np.log2(500))/(np.log2(8000)-np.log2(500)),0,1); return t_lo+(t_hi-t_lo)*x
def ir(sr,g,t_lo=1.0,t_hi=0.6,pre=0.005,seed=1):
    n=int(1.5*sr); t=np.arange(n)/sr; rng=np.random.default_rng(seed); h=np.zeros(n)
    for lo,hi in OCT:
        nb=sosfilt(butter(3,[lo,min(hi,0.45*sr)],'bandpass',fs=sr,output='sos'),rng.standard_normal(n))
        fc=np.sqrt(lo*hi); h+=nb*np.exp(-6.91*t/t60(fc,t_lo,t_hi))
    h*=(t>pre); h*=g/np.sqrt((h**2).sum()); h[0]=1.0; return h
def addroom2(sr,x,g,t_lo=1.0,t_hi=0.6): return fftconvolve(x,ir(sr,g,t_lo,t_hi))[:len(x)]
