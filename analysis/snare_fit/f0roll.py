import sys,numpy as np, warnings; warnings.filterwarnings('ignore')
from rolllib import load
from room2 import addroom2
from scipy.signal import butter,sosfiltfilt
F0={'piccolo':(220,290),'5in':(215,260),'6.5in':(195,240)}
def m(sr,x,s,dry=False):
    o=np.argmax(np.abs(x)>0.1*np.abs(x).max()); x=x[o:]
    y=sosfiltfilt(butter(3,F0[s],'bandpass',fs=sr,output='sos'),x); a,b=int(.1*sr),int(.5*sr)
    fr=10*np.log10(np.sum(y[a:b]**2)/np.sum(sosfiltfilt(butter(3,[150,10000],'bandpass',fs=sr,output='sos'),x)[a:b]**2))
    n=int(.005*sr); e=20*np.log10(np.sqrt(np.convolve(y**2,np.ones(n)/n,'same'))[a:b]+1e-12)
    # sustain after the roll's end: f0 band level 100-300 ms after the last stroke relative to during
    return fr, np.percentile(e,90)-np.percentile(e,10)
for s,rn in (('piccolo','piccolo'),('5in','middle'),('6.5in','large')):
    sr,x=load(f'/home/user/ref/roll/{rn}.wav'); r=m(sr,x,s)
    out=[f'{s:7s} ref f0 share {r[0]:5.1f} dB, f0 fluct {r[1]:4.1f} dB']
    for d in sys.argv[1:]:
        sr,y=load(f'{d}/sd_{s}_on_roll.wav'); v=m(sr,addroom2(sr,y,.35),s); out.append(f'{d[5:10]} {v[0]:5.1f} / {v[1]:4.1f}')
    print(' | '.join(out))
