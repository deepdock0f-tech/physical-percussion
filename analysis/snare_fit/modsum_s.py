import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from modlib import *
print('dir      | per size: 15-30 Hz (strokes) / 60-120 Hz (bounces) / 120-250, mean over 3 bands, model - ref dB')
res={}
for d in sys.argv[1].split(','):
    out=[]
    for s in tuple(os.environ.get('SIZES','piccolo,5in,6.5in').split(',')):
        sr,x=load(f'/home/user/ref/roll/{REF[s]}.wav'); on=np.argmax(np.abs(x)>0.05)
        sr2,y=load(f'{d}/sd_{s}_on_roll.wav'); y=addroom(sr2,y)
        dd=np.mean([np.array(ms(sr2,y,int(0.5*sr2),lo,hi))-np.array(ms(sr,x,on+int(0.05*sr),lo,hi)) for lo,hi in ((150,600),(600,2000),(2000,8000))],axis=0)
        out.append(f'{dd[1]:+4.1f} {dd[3]:+4.1f} {dd[4]:+4.1f}')
    print(f'{d[-7:]:8s}',' | '.join(out))
