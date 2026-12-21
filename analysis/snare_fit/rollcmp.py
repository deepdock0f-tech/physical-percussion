import sys, os, numpy as np, scipy.io.wavfile as w
from scipy.signal import butter,sosfiltfilt,find_peaks
sys.path.insert(0,'/home/user/scratch')
from room2 import addroom2
addroom=lambda sr,x: addroom2(sr,x,0.35)
def load(p):
    sr,x=w.read(p); x=x.astype(float); x=x.mean(1) if x.ndim>1 else x; return sr,x/32768
def feats(sr,x):
    y=sosfiltfilt(butter(4,[1500,8000],'bandpass',fs=sr,output='sos'),x)
    n=int(0.001*sr); e=np.sqrt(np.convolve(y**2,np.ones(n)/n,'same')); db=20*np.log10(e/e.max()+1e-9)
    on=np.argmax(db>-30); a,b=on+int(0.05*sr),on+int(0.5*sr)
    p,_=find_peaks(db[a:b],prominence=4,distance=int(0.003*sr)); d=np.diff(p)/sr*1000
    sdb=db[a:b]
    n6=int(0.006*sr); e6=np.sqrt(np.convolve(y**2,np.hanning(n6)/np.hanning(n6).sum(),'same')); d6=20*np.log10(e6/e6.max()+1e-9)
    pk,_=find_peaks(d6[on:on+int(0.6*sr)],prominence=2,distance=int(0.025*sr))
    seg=x[a:b]; F=np.abs(np.fft.rfft(seg*np.hanning(len(seg))))**2; f=np.fft.rfftfreq(len(seg),1/sr)
    bands=[(100,200),(200,400),(400,800),(800,1600),(1600,3200),(3200,6400),(6400,12800)]
    be=np.array([10*np.log10(F[(f>=l)&(f<h)].sum()+1e-30) for l,h in bands]); be-=be.max()
    cen=(F*f).sum()/F.sum()
    G=np.abs(np.fft.rfft(seg*np.hanning(len(seg)))); fg=np.fft.rfftfreq(len(seg),1/sr); Gd=20*np.log10(G+1e-12)
    from scipy.ndimage import median_filter
    k=(fg>800)&(fg<8000); res=Gd[k]-median_filter(Gd,size=int(400/(fg[1])))[k]
    tonal=np.percentile(res,99)
    yl=sosfiltfilt(butter(4,[100,300],'bandpass',fs=sr,output='sos'),x); el=np.sqrt(np.convolve(yl**2,np.hanning(n6)/np.hanning(n6).sum(),'same'))
    ldb=20*np.log10(el[a:b]+1e-12); ldep=np.percentile(ldb,90)-np.percentile(ldb,10)
    hdb=20*np.log10(e6[a:b]+1e-12); hdep=np.percentile(hdb,90)-np.percentile(hdb,10)
    ldb_full=20*np.log10(el+1e-12)
    pl,_=find_peaks(ldb_full[on:on+int(0.5*sr)],prominence=3,distance=int(0.025*sr))
    pv=ldb_full[on:][pl]; iv=np.diff(pl)/sr*1000
    y2=sosfiltfilt(butter(4,[2000,10000],'bandpass',fs=sr,output='sos'),x)
    n1=int(0.001*sr); e1=np.sqrt(np.convolve(y2**2,np.ones(n1)/n1,'same'))[a:b:n1]; j=np.diff(20*np.log10(e1+1e-12))
    return dict(jump=np.percentile(j,99),jump90=np.percentile(j,90),pstd=np.std(pv),icv=np.std(iv)/np.mean(iv),imean=np.mean(iv),tonal=tonal,ldep=ldep,hdep=hdep,micro_med=np.median(d),micro_iqr=np.percentile(d,75)-np.percentile(d,25),stroke_int=np.mean(np.diff(pk))/sr*1000,
                depth=np.percentile(sdb,90)-np.percentile(sdb,10),cent=cen,bands=be)
def show(name,o):
    print(f"{name:22s} jump p99 {o['jump']:4.1f} p90 {o['jump90']:4.1f} dB/ms  tonal {o['tonal']:4.1f} dB  lowmod {o['ldep']:4.1f}  himod {o['hdep']:4.1f}  strokes {o['imean']:4.0f} ms cv {o['icv']:.2f} lvl sd {o['pstd']:3.1f} dB micro {o['micro_med']:4.1f} ms (IQR {o['micro_iqr']:4.1f})  stroke {o['stroke_int']:5.1f} ms  depth {o['depth']:4.1f} dB  centroid {o['cent']:5.0f} Hz  bands",' '.join(f'{v:4.0f}' for v in o['bands']))
REF={'piccolo':'piccolo','5in':'middle','6.5in':'large'}
for s in sys.argv[2:] if len(sys.argv)>2 else ('piccolo','5in','6.5in'):
    sr,x=load(f'/home/user/ref/roll/{REF[s]}.wav'); show(f'ref {s}',feats(sr,x))
    for d in sys.argv[1].split(','):
        sr,x=load(f'{d}/sd_{s}_on_roll.wav' if not os.path.exists(f'{d}/sd_{s}_on_roll_x.wav') else f'{d}/sd_{s}_on_roll_x.wav'); x=addroom(sr,x); show(f'{d} {s}',feats(sr,x))
