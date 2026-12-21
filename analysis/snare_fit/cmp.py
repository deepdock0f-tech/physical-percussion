import sys; sys.path.insert(0,'/home/user/scratch')
from feat import *
d=sys.argv[1]
sr,x=load('ref/snare.wav')
ref={('piccolo','off'):0.04,('5in','off'):1.13,('6.5in','off'):2.285,('piccolo','on'):3.35,('5in','on'):4.345,('6.5in','on'):5.35}
for (n,tag),t in ref.items():
  if len(sys.argv)>2 and n not in sys.argv[2].split(','): continue
  show(f'REF {n} {tag}',feats(cut(x,sr,t),sr))
  s2,y=load(f'{d}/sd_{n}_{tag}.wav'); show(f'MOD {n} {tag}',feats(cut(y,s2,0.02,0.98),s2))
