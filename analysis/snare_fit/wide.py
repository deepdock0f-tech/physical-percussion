import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
import scipy.io.wavfile as w
from roomlib import addroom
from scipy.signal import butter,sosfiltfilt
REF={'piccolo':'piccolo','5in':'middle','6.5in':'large'}
B=[(20,60),(60,100),(100,200),(200,400),(400,800),(800,1600),(1600,3200),(3200,6400),(6400,10000),(10000,14000),(14000,20000)]
def bands(sr,x):
    F=np.abs(np.fft.rfft(x*np.hanning(len(x))))**2; f=np.fft.rfftfreq(len(x),1/sr)
    b=np.array([10*np.log10(F[(f>=l)&(f<h)].sum()+1e-30) for l,h in B]); return b-b[3]
def stereo(sr,X,lo,hi):
    y=sosfiltfilt(butter(4,[lo,hi],'bandpass',fs=sr,output='sos'),X,axis=0); return np.corrcoef(y[:,0],y[:,1])[0,1]
print('bands rel. 200-400 Hz:',' '.join(f'{l}-{h}' for l,h in B))
for s in ('piccolo','5in','6.5in'):
    sr,X=w.read(f'/home/user/ref/roll/{REF[s]}.wav'); X=X.astype(float)/32768; x=X.mean(1); on=np.argmax(np.abs(x)>0.05*np.abs(x).max())
    seg=x[on+int(0.05*sr):on+int(0.5*sr)]
    print(f'ref {s:7s}',' '.join(f'{v:5.0f}' for v in bands(sr,seg)),' | L/R corr', ' '.join(f'{stereo(sr,X[on:on+int(.5*sr)],l,h):.2f}' for l,h in ((100,400),(400,2000),(2000,8000),(8000,16000))))
    # tail: level after the roll's end (last 0.15 s vs roll body)
    e=np.convolve(x**2,np.ones(int(0.01*sr))/int(0.01*sr),'same'); db=10*np.log10(e/e.max()+1e-12)
    print('    ref env every 50 ms from 0.45 s:',' '.join(f'{v:.0f}' for v in db[on+int(0.45*sr)::int(0.05*sr)]))
    for d in sys.argv[1].split(','):
        sr,x=w.read(f'{d}/sd_{s}_on_roll.wav'); x=x.astype(float); x=x if x.ndim==1 else x[:,0]; x=addroom(sr,x)
        print(f'{d[-5:]} {s:7s}',' '.join(f'{v:5.0f}' for v in bands(sr,x[int(0.55*sr):int(1.0*sr)])))
        e=np.convolve(x**2,np.ones(int(0.01*sr))/int(0.01*sr),'same'); db=10*np.log10(e/e.max()+1e-12)
        print('    model env every 50 ms from 1.95 s:',' '.join(f'{v:.0f}' for v in db[int(1.95*sr):int(2.9*sr):int(0.05*sr)]))
