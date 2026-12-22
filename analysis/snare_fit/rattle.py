import os,sys,numpy as np
from rolllib import load
from room2 import addroom2
from scipy.signal import butter,sosfiltfilt,stft
def f(sr,x):
    o=np.argmax(np.abs(x)>0.1*np.abs(x).max()); x=x[o+int(.1*sr):o+int(.5*sr)]
    out=[]
    fr,t,Z=stft(x,sr,nperseg=1024,noverlap=768); P=np.abs(Z)**2
    for lo,hi in ((1000,3000),(3000,8000)):
        m=(fr>lo)&(fr<hi); S=P[m]+1e-20; out.append(np.mean(np.exp(np.log(S).mean(0))/S.mean(0)))  # flatness
    tot=lambda lo,hi: 10*np.log10(P[(fr>lo)&(fr<hi)].sum())
    out.append(tot(2000,10000)-tot(150,1000))
    y=sosfiltfilt(butter(4,[2000,10000],'bandpass',fs=sr,output='sos'),x); n=int(.0005*sr)
    e=np.sqrt(np.convolve(y**2,np.ones(n)/n,'same')); e5=np.sqrt(np.convolve(y**2,np.ones(10*n)/(10*n),'same'))
    out.append(np.std(20*np.log10(e/e5+1e-9)))  # fine roughness of the hi envelope (dB) at <5 ms
    return out
print('                 flat1-3k flat3-8k hi-lo(dB) rough(dB)')
for s,r in [z for z in (('piccolo','piccolo'),('5in','middle'),('6.5in','large')) if z[0] in os.environ.get('SIZES','piccolo,5in,6.5in').split(',')]:
    sr,x=load(f'/home/user/ref/roll/{r}.wav'); print(f'{s:7s} ref     ',' '.join(f'{v:7.2f}' for v in f(sr,x)))
    for d in sys.argv[1:]:
        _,y=load(f'{d}/sd_{s}_on_roll.wav'); print(f'{s:7s} {d[5:12]:8s}',' '.join(f'{v:7.2f}' for v in f(sr,addroom2(sr,y,.35))))
