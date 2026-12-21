import sys,os,numpy as np
from strk import prof,REF,load,addroom2
T=[-3,-1,0,1,2,3,5,7,10,15,20,25,30,35]
def show(sr,x,name):
    pk,o=prof(sr,x); t=np.arange(-5,40,1000/sr)
    for k in [(500,1000),(1000,2500),(2500,6000)]:
        v=o[k]; print(f'{name:12s} {k[0]:5d}',' '.join(f'{v[np.argmin(abs(t-tt))]:5.1f}' for tt in T))
print(' '*18,' '.join(f'{t:5d}' for t in T))
for s in sys.argv[2:] or ('piccolo','5in','6.5in'):
    sr,x=load(f'/home/user/ref/roll/{REF[s]}.wav'); show(sr,x,f'ref {s}')
    for d in sys.argv[1].split(','):
        sr,x=load(f'{d}/sd_{s}_on_roll.wav'); x=addroom2(sr,x,0.35); show(sr,x,f'{os.path.basename(d)} {s}')
