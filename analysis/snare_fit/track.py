import scipy.io.wavfile as w,numpy as np,sys
sr,x=w.read(sys.argv[1]); x=x.astype(float); x=x.mean(1) if x.ndim>1 else x; x/=32768
ons=[float(v) for v in sys.argv[2].split(',')]
lo,hi=float(sys.argv[3]),float(sys.argv[4])
W=int(0.06*sr); n=1<<16; f=np.fft.rfftfreq(n,1/sr); m=(f>lo)&(f<hi)
for k,t in enumerate(ons):
  seg=x[int(t*sr)-int(0.02*sr):int(t*sr)+int(1.2*sr)]
  i=np.argmax(np.abs(seg)>0.1*np.abs(seg).max()); seg=seg[i:]
  out=[]
  for c in np.arange(0.0,0.5,0.03):
    q=seg[int(c*sr):int(c*sr)+W]*np.hanning(W); X=np.abs(np.fft.rfft(q,n)); Xm=X*m
    j=np.argmax(Xm); out.append(f'{c:.2f}:{f[j]:.0f}({20*np.log10(X[j]+1e-9):.0f})')
  print(f'#{k} '+' '.join(out))
