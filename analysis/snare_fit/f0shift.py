import sys,os,numpy as np,warnings; warnings.filterwarnings('ignore')
from rolllib import load
from why import REF
from feat import cut
sr,R=load('/home/user/ref/snare.wav')
def pk(x,f,t0=0.01,t1=0.15):
    y=x[int(t0*sr):int(t1*sr)]; n=1<<18; Y=np.abs(np.fft.rfft(y*np.hanning(len(y)),n)); fr=np.fft.rfftfreq(n,1/sr)
    m=(fr>f*0.85)&(fr<f*1.15); i=np.argmax(Y*m)
    a,b,c=np.log(Y[i-1:i+2]); d=0.5*(a-c)/(a-2*b+c); return fr[i]+d*sr/n
F={'piccolo':265,'5in':236,'6.5in':220}
for s in F:
    r={t:pk(cut(R,sr,REF[(s,t)],0.6),F[s]) for t in('off','on')}
    out=f'ref {s:7s} off {r["off"]:6.1f} on {r["on"]:6.1f} shift {1200*np.log2(r["on"]/r["off"]):+5.1f} cent'
    for d in sys.argv[1:]:
        try:
            m={t:pk(cut(load(f'{d}/sd_{s}_{t}.wav')[1],sr,.0,.6),F[s]) for t in('off','on')}
            out+=f' | {os.path.basename(d)} off {m["off"]:6.1f} on {m["on"]:6.1f} {1200*np.log2(m["on"]/m["off"]):+5.1f} c'
        except Exception as e: pass
    print(out)
