import sys,os,numpy as np
from rolllib import load
from why import REF as HREF
from feat import cut
from room2 import addroom2
from scipy.signal import stft
sr,R=load('/home/user/ref/snare.wav')
def tr(sr,x,label):
    f,t,Z=stft(x,sr,nperseg=4096,noverlap=4096-480); P=20*np.log10(np.abs(Z)+1e-12)
    # strongest peaks 150-700 Hz in 30-150 ms
    k=(t>.03)&(t<.15); s=P[:,k].mean(1); m=(f>150)&(f<700)
    from scipy.signal import find_peaks
    p,_=find_peaks(s[m],distance=4); p=p[np.argsort(s[m][p])[-4:]]; fs=np.sort(f[m][p])
    out=[]
    for fp in fs:
        i=np.argmin(abs(f-fp)); row=P[i]
        out.append(f'{fp:4.0f}Hz '+' '.join(f'{row[np.argmin(abs(t-tt))]-P[:, np.argmin(abs(t-0.03))].max():5.1f}' for tt in (.03,.1,.2,.3)))
    print(f'{label:16s}',' | '.join(out))
for s in ('piccolo','5in','6.5in'):
  for sn in ('off','on'):
    tr(sr,cut(R,sr,HREF[(s,sn)],0.6),f'ref {s} {sn}')
    for d in sys.argv[1:]:
        if not os.path.exists(f'{d}/sd_{s}_{sn}.wav'): continue
        _,m=load(f'{d}/sd_{s}_{sn}.wav'); m=addroom2(sr,m,.35); tr(sr,cut(m,sr,0.02,0.6),f'{os.path.basename(d)} {s} {sn}')
