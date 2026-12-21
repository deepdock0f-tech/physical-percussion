import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from modlib import *
s=sys.argv[2]
for lo,hi in ((150,400),(400,1000),(1000,2500),(2500,8000)):
    sr,x=load(f'/home/user/ref/roll/{REF[s]}.wav'); on=np.argmax(np.abs(x)>0.05); r=np.array(ms(sr,x,on+int(0.05*sr),lo,hi))
    out=[]
    for d in sys.argv[1].split(','):
        for sn in ('on','off'):
            sr2,y=load(f'{d}/sd_{s}_{sn}_roll.wav'); y=addroom(sr2,y); m=np.array(ms(sr2,y,int(0.5*sr2),lo,hi))-r
            out.append(f'{d[-4:]}{sn} '+' '.join(f'{v:+3.0f}' for v in m))
    print(f'{lo:4d}-{hi:4d}',' | '.join(out))
