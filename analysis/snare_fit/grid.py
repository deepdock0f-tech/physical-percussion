import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore'); import scipy.io.wavfile as w
from why import R,sr0,REF
from feat import cut
from roomlib import addroom
from f0lib import row
from attlib import m as attm
for d in sys.argv[1:]:
    e1=[];e2=[];oc=[]
    for s in ('piccolo','5in','6.5in'):
        for sn in ('off','on'):
            rx=cut(R,sr0,REF[(s,sn)],0.45); _,dr=row(sr0,rx,s,0)
            sr,y=w.read(f'{d}/sd_{s}_{sn}.wav'); y=addroom(sr,y.astype(float))[:int(.45*sr)]; _,dm=row(sr,y,s,1)
            (e1 if sn=='off' else e2).append(dm-dr)
            oc.append(np.mean(np.abs(attm(sr,y)[2]-attm(sr0,rx)[2])))
    print(f'{d[-10:]:11s} f0-m1 err off',' '.join(f'{v:+4.0f}' for v in e1),' on',' '.join(f'{v:+4.0f}' for v in e2),f'| octave |d| {np.mean(oc):.1f}')
