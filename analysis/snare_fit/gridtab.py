import sys,os,glob,numpy as np,warnings; warnings.filterwarnings('ignore')
from rolllib import load
from why import REF
from feat import cut
from scipy.signal import butter,sosfiltfilt
sr,R=load('/home/user/ref/snare.wav')
F0={'piccolo':(262,273),'5in':(236,235),'6.5in':(222,217)}
def pk(x,f,t0=0.01,t1=0.15):
    y=x[int(t0*sr):int(t1*sr)]; n=1<<18; Y=np.abs(np.fft.rfft(y*np.hanning(len(y)),n)); fr=np.fft.rfftfreq(n,1/sr)
    m=(fr>f*0.85)&(fr<f*1.15); i=np.argmax(Y*m); a,b,c=np.log(Y[i-1:i+2]); d=0.5*(a-c)/(a-2*b+c); return fr[i]+d*sr/n
def f0env(x,f,T=(0.05,0.1)):
    y=sosfiltfilt(butter(2,[f*0.95,f*1.05],'bandpass',fs=sr,output='sos'),x)
    e=np.sqrt(np.convolve(y*y,np.ones(240)/240,'same')); d=20*np.log10(e+1e-12); d-=d.max(); return [d[int(t*sr)] for t in T]
def sz(x,T=(0.02,0.05)):
    lo=sosfiltfilt(butter(4,[150,350],'bandpass',fs=sr,output='sos'),x); hi=sosfiltfilt(butter(4,[2000,8000],'bandpass',fs=sr,output='sos'),x)
    r=lambda y,t: np.sqrt(np.mean(y[int(t*sr)-240:int(t*sr)+240]**2))
    L=max(r(lo,t) for t in np.arange(0.005,0.1,0.005)); return [20*np.log10(r(hi,t)/L) for t in T]
def row(name,off,on,f):
    sh=1200*np.log2(pk(on,f)/pk(off,f)); a=f0env(on,f); b=sz(on); return f'{name:16s} shift {sh:+6.0f}c  f0 50/100 {a[0]:6.1f} {a[1]:6.1f}  wires 20/50 {b[0]:6.1f} {b[1]:6.1f}'
for s in sys.argv[1].split(','):
    print(row('ref '+s, cut(R,sr,REF[(s,'off')],0.6), cut(R,sr,REF[(s,'on')],0.6), F0[s][0]))
    for d in sys.argv[2:]:
        p=f'{d}/sd_{s}_on.wav'
        if os.path.exists(p): print(row(os.path.basename(d), cut(load(f'{d}/sd_{s}_off.wav')[1],sr,0,.6), cut(load(p)[1],sr,0,.6), F0[s][1]))
