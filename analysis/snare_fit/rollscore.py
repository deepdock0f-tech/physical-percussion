import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from rolllib import *
dirs=sys.argv[1].split(','); sizes=sys.argv[2:] or ['piccolo','5in','6.5in']
print(f"{'':14s} {'size':8s} {'bands|d|':>8s} {'lowmod':>7s} {'himod':>6s} {'tonal':>6s} {'cent':>6s}")
for s in sizes:
    sr,x=load(f'/home/user/ref/roll/{REF[s]}.wav'); r=feats(sr,x)
    print(f"{'ref':14s} {s:8s} {'':8s} {r['ldep']:7.1f} {r['hdep']:6.1f} {r['tonal']:6.1f} {r['cent']:6.0f}")
    for d in dirs:
        sr,x=load(f'{d}/sd_{s}_on_roll.wav'); m=feats(sr,addroom(sr,x))
        print(f"{d[-12:]:14s} {s:8s} {np.mean(np.abs(m['bands']-r['bands'])):8.1f} {m['ldep']-r['ldep']:+7.1f} {m['hdep']-r['hdep']:+6.1f} {m['tonal']-r['tonal']:+6.1f} {m['cent']-r['cent']:+6.0f}")
