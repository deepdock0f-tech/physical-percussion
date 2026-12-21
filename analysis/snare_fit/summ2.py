# one line per variant: mean over sizes of key roll metrics
import sys,os,numpy as np,warnings; warnings.filterwarnings('ignore')
from rscore import score,PB
rows=[]
for d in sys.argv[1:]:
    o={s:score(f'{d}/sd_{s}_on_roll.wav',s) for s in ('piccolo','5in','6.5in')}
    sp=np.mean([[o[s][f'spk{b[0]}'] for b in PB[1:]] for s in o],0)
    m1=[o[s]['m1'] for s in o]; jm=np.mean([o[s]['jump'] for s in o]); E=np.mean([o[s]['E'] for s in o])
    ob=np.mean([o[s]['bands'] for s in o],0)
    rows.append((E,f'{os.path.basename(d.rstrip('/')):26s} E {E:4.2f} spike {sp[0]:+4.1f} {sp[1]:+4.1f} {sp[2]:+4.1f} jump {jm:+4.1f} m1 '+' '.join(f'{v:+5.1f}' for v in m1)+' oct '+' '.join(f'{v:+3.0f}' for v in ob)))
for e,r in sorted(rows): print(r)
