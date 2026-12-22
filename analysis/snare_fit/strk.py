# stroke-synchronous envelopes of a roll (steady part 0.1-0.5 s after the roll's onset)
import sys,os,numpy as np
from rolllib import load
from room2 import addroom2
from scipy.signal import butter,sosfiltfilt,find_peaks
BANDS=[(150,500),(500,1000),(1000,2500),(2500,6000),(6000,12000)]
def env(sr,x,lo,hi,ms=1.0):
    y=sosfiltfilt(butter(4,[lo,hi],'bandpass',fs=sr,output='sos'),x); n=int(ms/1000*sr); return np.sqrt(np.convolve(y**2,np.ones(n)/n,'same'))
def strokes(sr,x):
    e=env(sr,x,1500,8000,2); db=20*np.log10(e/e.max()+1e-9); on=np.argmax(db>-30)
    a,b=on+int(0.08*sr),on+int(0.5*sr)
    # onset = steepest rise of the 2 ms envelope, one per stroke
    d=np.diff(np.log(e+1e-9*e.max())); p,_=find_peaks(d[a:b],distance=int(0.028*sr)); 
    pk=np.sort(p[np.argsort(d[a:b][p])[-int((b-a)/sr*23*1.0):]])+a
    return pk
def prof(sr,x):
    pk=strokes(sr,x); out={}
    for lo,hi in BANDS:
        e=env(sr,x,lo,hi,1)
        seg=np.array([e[p-int(.005*sr):p+int(.04*sr)] for p in pk if p+int(.04*sr)<len(e)])
        m=np.mean(seg**2,0); out[(lo,hi)]=10*np.log10(m/m.max()+1e-12)
    return pk,out
def summ(sr,x,name):
    pk,o=prof(sr,x); t=np.arange(-5,40,1000/sr)
    s=f'{name:14s} n{len(pk):2d}'
    for k,v in o.items():
        ip=np.argmax(v); r=np.argmax(v>-10)  # first time within 10 dB of the peak
        sus=10*np.log10(np.mean(10**(v[(t>15)&(t<30)]/10)))
        s+=f' | {k[0]}-{k[1]}: pk {t[ip]:4.1f} ms rise {t[ip]-t[r]:3.1f} sus {sus:5.1f}'
    print(s)
REF={'piccolo':'piccolo','5in':'middle','6.5in':'large'}
if __name__=='__main__':
  for s in ('piccolo','5in','6.5in'):
    sr,x=load(f'/home/user/ref/roll/{REF[s]}.wav'); summ(sr,x,f'ref {s}')
    for d in sys.argv[1:]:
        sr,x=load(f'{d}/sd_{s}_on_roll.wav'); x=addroom2(sr,x,0.35); summ(sr,x,f'{os.path.basename(d)} {s}')
