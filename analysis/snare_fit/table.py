import sys; sys.path.insert(0,'/home/user/scratch')
from score import *
cands={'A':'/tmp/CA','B':'/tmp/CB'}
order=[('piccolo','off'),('5in','off'),('6.5in','off'),('piccolo','on'),('5in','on'),('6.5in','on')]
rows=[]
def bandsum(o,fc,lo,hi): m=(fc>=lo)&(fc<hi); return 10*np.log10(np.sum(10**(o[m]/10)))
from third import third
for k in order:
  segs={'Ref':cut(X0,sr0,REF[k])}
  for c,d in cands.items():
    s2,y=load(f'{d}/sd_{k[0]}_{k[1]}.wav'); segs[c]=cut(y,s2,0.02,0.98)
  for c,seg in segs.items():
    F=feats(seg,sr0); fc,o=third(seg,sr0,0,0.15); o=o-bandsum(o,fc,150,800)
    pk=F['peaks'][0][0] if F['peaks'] else 0
    main=max(F['peaks'],key=lambda p:p[1])[0]
    rows.append((k[0],k[1],c,main,bandsum(o,fc,1600,3200),bandsum(o,fc,3200,6400),bandsum(o,fc,6400,12800),F['cent_0-20'],F['cent_20-60'],F['cent_60-150'],F['band_t20_ms'][1],F['band_t20_ms'][5]))
print('| 太鼓 | スネア | 音 | 主な山 Hz | 1.6–3.2k dB | 3.2–6.4k dB | 6.4–12.8k dB | 重心 0–20ms | 20–60ms | 60–150ms | 200–400Hz 20dB減衰 ms | 3.2–6.4k 20dB減衰 ms |')
print('|'+'---|'*12)
for r in rows:
  print(f'| {r[0]} | {"あり" if r[1]=="on" else "なし"} | {"参照" if r[2]=="Ref" else "候補"+r[2]} | {r[3]:.0f} | {r[4]:.0f} | {r[5]:.0f} | {r[6]:.0f} | {r[7]:.0f} | {r[8]:.0f} | {r[9]:.0f} | {r[10]:.0f} | {r[11]:.0f} |')
