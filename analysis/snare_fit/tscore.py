import sys,os,numpy as np,warnings; warnings.filterwarnings('ignore')
from mlines import bandmax
from rolllib import load
from why import REF
from feat import cut
sr,R=load('/home/user/ref/snare.wav')
ref={(s,sn):bandmax(cut(R,sr,REF[(s,sn)],0.6),sr)[1] for s in ('piccolo','5in','6.5in') for sn in ('off','on')}
for d in sys.argv[1:]:
    row=[];err={}
    for sn in ('off','on'):
        for s in ('piccolo','5in','6.5in'):
            _,y=load(f'{d}/sd_{s}_{sn}.wav'); o=bandmax(cut(y,sr,0.02,0.6),sr)[1]
            dd=np.array(o)-np.array(ref[(s,sn)]); err[(s,sn)]=dd; row.append(np.sqrt(np.mean(dd**2)))
    print(f'{os.path.basename(d):10s} rms off p/5/6.5 '+' '.join(f'{v:5.1f}' for v in row[:3])+' | on '+' '.join(f'{v:5.1f}' for v in row[3:])+f' | all {np.sqrt(np.mean(np.array(row)**2)):5.1f}')
    if os.environ.get('V'):
        for k,v in err.items(): print('     ',k,' '.join(f'{x:+6.1f}' for x in v))
