import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from rolllib import *
def wh(b): return np.mean(b[4:6])-np.mean(b[2:4])
for s in tuple(os.environ.get('SIZES','piccolo,5in,6.5in').split(',')):
    sr,x=load(f'/home/user/ref/roll/{REF[s]}.wav'); r=feats(sr,x)
    out=[f"ref wires-head {wh(r['bands']):+.1f} low {r['ldep']:.1f} hi {r['hdep']:.1f}"]
    for d in sys.argv[1].split(','):
        sr,x=load(f'{d}/sd_{s}_on_roll.wav'); m=feats(sr,addroom(sr,x))
        out.append(f"{d[-6:]} {wh(m['bands'])-wh(r['bands']):+.1f} {m['ldep']-r['ldep']:+.1f} {m['hdep']-r['hdep']:+.1f} b{np.mean(np.abs(m['bands']-r['bands'])):.1f}")
    print(s,' | '.join(out))
