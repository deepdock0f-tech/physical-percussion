import sys; sys.path.insert(0,'/home/user/scratch')
from es2 import show
from feat import load,cut
for d in sys.argv[1:]:
  for s in ('5in',):
    sr,x=load(f'{d}/sd_{s}_off.wav'); show(f'{d[-12:]} {s} off',cut(x,sr,0,0.4),sr)
