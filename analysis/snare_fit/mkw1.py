import numpy as np, scipy.io.wavfile as w, warnings; warnings.filterwarnings('ignore')
from rolllib import load
from room2 import addroom2
from why import REF
from feat import cut
import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
sr=48000; O='/mnt/project-files/snare/wires1'
sizes=[('piccolo','piccolo'),('5in','middle'),('6.5in','large')]
_,R=load('/home/user/ref/snare.wav')
def seq(d,s):
    a=load(f'{d}/sd_{s}_on.wav')[1][:sr]; b=load(f'{d}/sd_{s}_on_roll.wav')[1]
    return np.r_[a,np.zeros(sr//4),b]
def refseq(s,f):
    a=cut(R,sr,REF[(s,'on')],1.0); b=load(f'/home/user/ref/roll/{f}.wav')[1][:3*sr]
    return np.r_[a,np.zeros(sr//4),b]
fig,ax=plt.subplots(3,3,figsize=(15,10))
for i,(s,f) in enumerate(sizes):
    xs={'now':addroom2(sr,seq('/tmp/NOW',s),0.35),'new':addroom2(sr,seq('/tmp/NEW',s),0.35)}
    g=0.5/max(np.abs(v).max() for v in xs.values())
    for k,v in xs.items(): w.write(f'{O}/wires1_{s}_{k}_single_then_roll_with_room.wav',sr,(v*g).astype(np.float32))
    for j,(name,x) in enumerate([('reference',refseq(s,f)),('now',xs['now']),('new',xs['new'])]):
        a=ax[i][j]; x=x/np.abs(x).max(); a.specgram(x+1e-9,NFFT=2048,Fs=sr,noverlap=1536,cmap='magma',vmin=-120,vmax=-20); a.set_ylim(0,8000); a.set_title(f'{s} {name}')
plt.tight_layout(); plt.savefig(f'{O}/spectrogram_wires1.png',dpi=80)
