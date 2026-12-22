# the owner's criterion: 300-450 down, nothing else worse. Roll bands rel. fundamental (diff vs ref) + singles
import sys,os,numpy as np,warnings; warnings.filterwarnings('ignore')
from rolllib import load
from room2 import addroom2
import bal, sscore
B=bal.B
def roll(d,s,r):
    sr,x=load(f'/home/user/ref/roll/{r}.wav'); R=bal.lv(sr,x); _,y=load(f'{d}/sd_{s}_on_roll.wav'); return (bal.lv(sr,addroom2(sr,y,.35))-R)[1:]
for d in sys.argv[1:]:
    o=[]
    for s,r in (('5in','middle'),('6.5in','large')):
        D=roll(d,s,r); o.append(f"{s}: 300-450 {D[0]:+5.1f} 450-1k {D[1]:+5.1f} 1-2k {D[2]:+5.1f} wires-mids {D[3]-np.mean(D[[0,2]]):+5.1f}")
    ss=sscore.one(d); on=[v for v in ss if v[0]=='on']
    print(f'{os.path.basename(d):12s}',' | '.join(o),'| single on: shape',' '.join(f'{v[2]:.1f}' for v in on),'m1',' '.join(f'{v[3]:+.1f}' for v in on))
