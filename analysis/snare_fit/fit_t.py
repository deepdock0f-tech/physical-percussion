import sys, numpy as np, scipy.io.wavfile as w
sys.path.insert(0,'/home/user/physical-percussion/analysis')
import sd_modes as S
from scipy.special import jv, jn_zeros
RHO,C=1.2,343.0
TH=np.radians(30)
def ref_spec(t):
  sr,x=w.read('/home/user/ref/snare.wav'); x=x.astype(float).mean(1)
  seg=x[int((t-0.02)*sr):int((t+1)*sr)]; i=np.argmax(np.abs(seg)>0.1*np.abs(seg).max()); seg=seg[i:i+int(0.3*sr)]
  n=1<<15; X=np.abs(np.fft.rfft(seg*np.hanning(len(seg)),n)); f=np.fft.rfftfreq(n,1/sr); return f,X
def mode_list(Tb,Tc,L,mmax=5,nt=5):
  out=[]
  for m in range(mmax+1): out+=S.solve_m(S.A,m,L,Tb,Tc,ntrack=nt)
  return out
def shapes(d,r):
  m=d['m']; j=jn_zeros(m,S.NB); lam=2*np.pi if m==0 else np.pi; N=1/np.sqrt(lam*S.A**2/2*jv(m+1,j)**2)
  return N, j
def model_spec(modes,L,f,rs=0.35,gint=(4.0,8.0,0.8)):
  X=np.zeros_like(f,dtype=complex); wv=2*np.pi*f
  for d in modes:
    m=d['m']; N,j=shapes(d,rs)
    phib=(np.array(d['cb'])*N*jv(m,j*rs)).sum()
    k=2*np.pi*d['f']/C; kap=k*np.sin(TH)
    x,wq=np.polynomial.legendre.leggauss(80); r=(x+1)/2*S.A; wr=wq*S.A/2
    Rb=(np.array(d['cb'])[:,None]*N[:,None]*jv(m,np.outer(j/S.A,r))).sum(0); Rc=(np.array(d['cc'])[:,None]*N[:,None]*jv(m,np.outer(j/S.A,r))).sum(0)
    Hb=(Rb*jv(m,kap*r)*r*wr).sum(); Hc=(Rc*jv(m,kap*r)*r*wr).sum()
    m0=0.5 if m==0 else 1.0; cm=1.0 if m==0 else 0.5
    g=RHO*m0*(Hb+Hc*np.exp(-1j*k*L*np.cos(TH)))
    gam=d['gamma_rad']+gint[0]+gint[1]*(d['f']/1000)**gint[2]
    w0=2*np.pi*d['f']
    X+=cm*phib*g*wv**2/(w0**2-wv**2+2j*gam*wv)
  return np.abs(X)
if __name__=='__main__':
  L=float(sys.argv[1]); t=float(sys.argv[2])
  f,R=ref_spec(t); msk=(f>140)&(f<900)
  Rd=20*np.log10(R[msk]+1e-9); Rd-=Rd.mean()
  best=[]
  for Tb in np.geomspace(float(sys.argv[3]),float(sys.argv[4]),int(sys.argv[5])):
    for ratio in np.geomspace(0.5,3.0,9):
      Tc=Tb*ratio
      md=mode_list(Tb,Tc,L)
      M=model_spec(md,L,f[msk]); Md=20*np.log10(M+1e-12); Md-=Md.mean()
      cc=np.corrcoef(Rd,Md)[0,1]
      best.append((cc,Tb,Tc)); print(f'{Tb:.0f} {Tc:.0f} {cc:.3f}',flush=True)
  best.sort(reverse=True); print('BEST',best[:5])
