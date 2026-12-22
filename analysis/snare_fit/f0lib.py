import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore'); import scipy.io.wavfile as w
from why import R,sr0,REF
from feat import cut
from scipy.signal import butter,sosfiltfilt
from roomlib import addroom
F0={'piccolo':(262,273),'5in':(236,235),'6.5in':(222,217)}
F1={'piccolo':(352,372),'5in':(346,343),'6.5in':(338,338)}
TS=[10,30,60,100,200]
def tr(sr,x,f):
    y=sosfiltfilt(butter(2,[f*0.95,f*1.05],'bandpass',fs=sr,output='sos'),x); n=int(0.01*sr); return 20*np.log10(np.sqrt(np.convolve(y**2,np.ones(n)/n,'same'))+1e-12)
def row(sr,x,s,i):
    x=np.asarray(x,float); o=np.argmax(np.abs(x)>0.1*np.abs(x).max()); a=tr(sr,x,F0[s][i]); b=tr(sr,x,F1[s][i])
    A=np.array([a[o+int(t/1000*sr)] for t in TS]); B=np.array([b[o+int(t/1000*sr)] for t in TS]); return A-A.max(), A[0]-B[0]
