import sys,numpy as np
from rolllib import load
from room2 import addroom2
def m(sr,x):
    n=int(.01*sr); e=np.sqrt(np.convolve(x**2,np.ones(n)/n,'same')); o=np.argmax(e>0.05*e.max())
    return 20*np.log10(e[o:o+int(.04*sr)].max())-20*np.log10(np.sqrt(np.mean(x[o+int(.1*sr):o+int(.5*sr)]**2)))
for d in sys.argv[1:]:
    r=[]
    for s in ('piccolo','5in','6.5in'):
        sr,x=load(f'{d}/sd_{s}_on_roll.wav'); r.append(m(sr,addroom2(sr,x,.35)))
    print(d,' '.join(f'{v:+5.1f}' for v in r))
