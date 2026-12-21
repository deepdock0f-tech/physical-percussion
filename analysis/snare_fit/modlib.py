import sys,os; sys.path.insert(0,'/home/user/scratch')
import numpy as np, warnings; warnings.filterwarnings('ignore')
from rolllib import load, REF
from roomlib import addroom
from scipy.signal import butter,sosfiltfilt
MB=[(5,15),(15,30),(30,60),(60,120),(120,250)]
def ms(sr,x,a,lo,hi):
    y=sosfiltfilt(butter(4,[lo,hi],'bandpass',fs=sr,output='sos'),x)
    e=np.abs(y); e=sosfiltfilt(butter(2,400,fs=sr,output='sos'),e)
    seg=e[a:a+int(0.45*sr)]; seg=seg/seg.mean()
    F=np.abs(np.fft.rfft((seg-1)*np.hanning(len(seg))))**2; f=np.fft.rfftfreq(len(seg),1/sr)
    tot=F[(f>=5)&(f<400)].sum()
    return [10*np.log10(F[(f>=l)&(f<h)].sum()/len(seg)+1e-12) for l,h in MB]
