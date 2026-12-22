import sys; sys.path.insert(0,'/home/user/scratch')
from feat import *
def third(seg,sr,a=0,b=0.15):
  q=seg[int(a*sr):int(b*sr)]; n=1<<16; X=np.abs(np.fft.rfft(q*np.hanning(len(q)),n))**2; f=np.fft.rfftfreq(n,1/sr)
  fc=1000*2**(np.arange(-12,13)/3); out=[]
  for c in fc:
    m=(f>=c/2**(1/6))&(f<c*2**(1/6)); out.append(10*np.log10(X[m].sum()+1e-20))
  return fc,np.array(out)
if __name__=='__main__':
 sr,x=load('ref/snare.wav')
 for lab,fn,t in [('REF',None,4.345),('MOD','/tmp/A/sd_5in_on.wav',0.02)]:
   if fn: s2,y=load(fn); seg=cut(y,s2,t)
   else: seg=cut(x,sr,t)
   fc,o=third(seg,sr); o-=o[(fc>180)&(fc<300)].max()
   print(lab,' '.join(f'{c:.0f}:{v:.0f}' for c,v in zip(fc,o) if c>=150))
