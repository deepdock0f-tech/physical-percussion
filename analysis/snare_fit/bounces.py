import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from rolllib import load, REF
from roomlib import addroom
from sync import env, strokes
from scipy.signal import find_peaks
def per_stroke(sr,x,a,b,k=6):
    on=strokes(sr,x,a,b); e=env(sr,x,1000,6000,0.5); d=20*np.log10(e+1e-12)
    rows=[]
    for o in on[1:k+1]:
        seg=d[o-int(0.002*sr):o+int(0.04*sr)]; p,pr=find_peaks(seg,prominence=2.5,distance=int(0.0012*sr))
        top=seg.max(); rows.append(' '.join(f'{(i/sr*1e3-2):.0f}:{seg[i]-top:.0f}' for i in p if seg[i]-top>-12))
    return rows
for s in os.environ.get('SIZES','5in').split(','):
    sr,x=load(f'/home/user/ref/roll/{REF[s]}.wav'); o=np.argmax(np.abs(x)>0.05)
    print('ref',s); [print('   ',r) for r in per_stroke(sr,x,o,o+int(0.55*sr))]
    for d in sys.argv[1].split(','):
        sr,x=load(f'{d}/sd_{s}_on_roll.wav'); x=addroom(sr,x); print(d,s); [print('   ',r) for r in per_stroke(sr,x,int(0.3*sr),int(1.9*sr))]
