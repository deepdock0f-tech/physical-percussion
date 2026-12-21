import os,sys,numpy as np
from rolllib import load
from room2 import addroom2
B=[(150,300),(300,450),(450,1000),(1000,2000),(2000,5000),(5000,10000)]
def lv(sr,x,a=.1,b=.5):
    o=np.argmax(np.abs(x)>0.1*np.abs(x).max()); q=x[o+int(a*sr):o+int(b*sr)]
    S=np.abs(np.fft.rfft(q*np.hanning(len(q))))**2; f=np.fft.rfftfreq(len(q),1/sr)
    L=np.array([10*np.log10(S[(f>=a)&(f<b)].sum()) for a,b in B]); return L-L[0]
SZ=os.environ.get('SIZES','piccolo,5in,6.5in').split(',')
for s,r in (('piccolo','piccolo'),('5in','middle'),('6.5in','large')):
    if s not in SZ: continue
    sr,x=load(f'/home/user/ref/roll/{r}.wav'); R=lv(sr,x)
    for d in sys.argv[1:]:
        _,y=load(f'{d}/sd_{s}_on_roll.wav'); M=lv(sr,addroom2(sr,y,.35)); D=(M-R)[1:]
        print(f'{s:7s} {os.path.basename(d.rstrip("/")):14s}',' '.join(f'{v:+6.1f}' for v in D),f' wires-vs-mids {D[3]-np.mean(D[[0,2]]):+5.1f}')
