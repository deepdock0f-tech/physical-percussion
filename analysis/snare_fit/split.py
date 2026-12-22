import sys,os,numpy as np,warnings; warnings.filterwarnings('ignore')
from rolllib import load
from why import REF
from feat import cut
from scipy.signal import butter,sosfiltfilt
sr,R=load('/home/user/ref/snare.wav')
B=[(300,450),(450,700),(700,1000),(1000,2000)]
F0={'piccolo':(262,273),'5in':(236,235),'6.5in':(222,217)}
W=[(0.005,0.025),(0.05,0.1),(0.15,0.35)]
def lev(x,a,b,w):
    y=sosfiltfilt(butter(3,[a,b],'bandpass',fs=sr,output='sos'),x); s=y[int(w[0]*sr):int(w[1]*sr)]; return 10*np.log10(np.mean(s*s)+1e-30)
def prof(x,f):
    out=[]
    for w in W:
        l0=lev(x,f*0.9,f*1.1,w); out.append([lev(x,a,b,w)-l0 for a,b in B])
    return out
sn=os.environ.get('SN','off')
print('band level − f0 band level (dB), bands',B,'; windows',W)
for s in ('piccolo','5in','6.5in'):
    rows=[('ref',prof(cut(R,sr,REF[(s,sn)],0.6),F0[s][0]))]
    for d in sys.argv[1:]:
        p=f'{d}/sd_{s}_{sn}.wav'
        if os.path.exists(p):
            y=load(p)[1]
            if os.environ.get('ROOM'):
                from room2 import addroom2; y=addroom2(sr,y,float(os.environ['ROOM']))
            rows.append((os.path.basename(d)[:10],prof(cut(y,sr,0.0,0.6),F0[s][1])))
    for n,pr in rows: print(f'{s:7s} {n:10s}',' | '.join(' '.join(f'{v:6.1f}' for v in r) for r in pr))
