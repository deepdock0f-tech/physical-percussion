import sys,numpy as np, warnings; warnings.filterwarnings('ignore')
from rolllib import load
from room2 import addroom2
def pur(sr,x,lo,hi):
    o=np.argmax(np.abs(x)>0.1*np.abs(x).max()); q=x[o+int(.1*sr):o+int(.5*sr)]
    S=np.abs(np.fft.rfft(q*np.hanning(len(q)),1<<17))**2; f=np.fft.rfftfreq(1<<17,1/sr)
    k=(f>lo)&(f<hi); fp=f[k][np.argmax(np.convolve(S[k],np.ones(9)/9,'same'))]
    a=S[(f>fp*0.97)&(f<fp*1.03)].sum(); b=S[k].sum(); c=S[(f>140)&(f<fp*0.94)].sum()
    return fp, 10*np.log10(a/b), 10*np.log10(c/b)
s,rn,lo,hi=sys.argv[1],sys.argv[2],float(sys.argv[3]),float(sys.argv[4])
sr,x=load(f'/home/user/ref/roll/{rn}.wav'); print('ref', ' '.join(f'{v:6.1f}' for v in pur(sr,x,lo,hi)))
for d in sys.argv[5:]:
    _,y=load(f'{d}/sd_{s}_on_roll.wav'); print(d[5:], ' '.join(f'{v:6.1f}' for v in pur(sr,addroom2(sr,y,.35),lo,hi)))
